# Authentic firmware: the route by which each machine reaches NT

Goal and method: [prom-from-scratch.md](prom-from-scratch.md). shoji's own build is to produce every PROM image from our source and resources, with no SGI image as an input, as a one-for-one Rust translation that builds both byte orders. This document records what each machine does today and where each flash layout stands. Where it describes a route that packs or patches the user's SGI image, that route is interim until the machine's from-scratch PROM exists. The ladder in section 1 agrees with the new design through step 3. Its step 4 is not addressed by it.

Status: design, with parts built. Built: the Indy's route (section 3.1); the O2's little-endian PROM rebuild with the ARC library inside, and its dual image (sections 3.2 and 11.2.2, [O2 status](../status/ip32-o2.md)); and the chain loader on the Origin 200, 2000, 300 and the Fuel, which runs on QEMU (section 1.2, [chain-load](chain-load.md), [status pages](../status/README.md)). Built since, not yet run: the rebuilt IP35 and IP27 PROMs' own hand-over to the layer (section 1.3, feature `nt-handover`), which builds little-endian and passes its host tests, with the layer placed in the PROM image itself by the packer on both machines. Not built: the Origin, IP35 and Octane PROM rebuilds as complete little-endian firmware. The final route on every machine is our rebuilt SGI PROM built little-endian with the ARC library linked in, beside the same PROM built big-endian (SGI's stock PROM until the rebuild is complete): section 11 and [D-0031](../decisions/D-0031-two-firmwares-alpha-style.md) as amended on 2026-11-27. Until a machine's rebuild is complete its working route is chain-loading from the stock PROM (section 1.2). Not independently reviewed. QEMU and iris were read, not run. Every "observed" below is a reading of a shipped binary or a result in the notebooks, and each emulator result is a result of that model, not of hardware. Property and option names are placeholders until the owner names them.

Ratings are the six of QEMU's SGI manual pages: established, observed, software expectation, inferred, approximation, unknown.

Read against: shoji `main` `0648d66`, chips `8f8f49c5` (`software/firmware/byte-order.md`, `devices/mc`, `platforms/ip27`, `platforms/ip35`); for the reset byte-order answers in section 7, chips `d053c6b0` (Indy, O2, Octane) and `348a7751` (Origin, Fuel, Tezro); QEMU `sgi-origami` `e5dd758b28e` for property names; and the iris `spike/indy-prom-hook` facts recorded in [indy-firmware-handoff](indy-firmware-handoff.md). Section 11 and the second round of answers in section 7 read chips `c52e766d` (the reviewed firmware pages) and the dual-boot pages: `f6323416` (IP22, IP27, IP35), `c083ed27` (O2), `51587d93` (Octane) and `cfd642ee` (Indy, section 7). Each fact names its page commit.

## Summary

- Today the Indy runs SGI's stock PROM with a 25-word hook, the O2 runs our little-endian PROM rebuild with the ARC layer inside, and the Origins and the Fuel run the stock PROM and a chain loader, and the Octane runs the ARC stage at the reset vector, where an emulator property (`x-cpu-byte-order`) makes the CPU little-endian. The reset-vector stage proved the layer and the HALs. It stays as the bring-up and diagnostics tool ([section 4](#4-the-arc-library-and-the-bring-up-tool)), not as a route.
- The working routes use a real hardware mechanism on every machine (section 1.2) and stay each machine's route until its PROM rebuild is complete.
- The final route is a ladder of four steps, the same on every machine:
  1. a 1:1 Rust rebuild of the stock PROM, proven identical by device-request traces.
  2. a little-endian build of that PROM, whose hardware set-up differs from step 1 in byte order and nothing else.
  3. the shared ARC library (crate `arcfw`, renamed from `ntarc`) linked into that build, so NT is one more thing the PROM boots.
  4. little-endian reached the way the hardware does it, with the emulator modelling the latch instead of a property that
     restarts the CPU.
- The machines differ most at step 4, because the byte-order source differs. The Indy has a real software route (write the
  CPU-board EEPROM, then `WR_ST`). The O2's source is a mode ROM that software cannot change. The Origin, Fuel and Octane
  sources are unknown, and no emulator model of an authentic latch for them should be written until the RE requests in section 7 are answered.
- The Indy's PROM hook cannot become a boot shim alone. The stock PROM tests Config bit 15 as the first thing after writing Config and reads no RAM, restart block or marker first (established, listings of six images). The hook and the big-endian stub go only when step 2 replaces SGI's PROM image.
- The owner wants a machine that starts IRIX (big-endian) or NT (little-endian). Section 11 designs it. Where the PROM can be reflashed in place (the Origins and the IP35 family) the flash holds two firmwares, as a DEC Alpha does: a small start-up block that runs in either order, the rebuilt PROM built big-endian (SGI's stock PROM until the rebuild is complete), and the same PROM built little-endian with the ARC library, which boots NT. The stored mode word chooses which runs. The shim is the installer; each firmware has a switch command (`boot ... nt` on the big-endian side) that flips the word and resets once; ordinary boots never write flash. Only the little-endian side carries the "powered" badge. Neither family has room for both builds as stored, so both are stored compressed (the IP35 family by estimate, section 11.3, [ip27-compressed-prom](ip27-compressed-prom.md)). The Indy, O2 and Octane keep one image holding two builds (sizes in section 11.3). The O2 and Octane have no software route to the other order.
- Section 12 designs the boot experience: staying on NT needs no extra reset, a switch is made from the OS being left with one reset decided in the first instructions, and each machine's fastest authentic reset is picked (the Octane has none).
- The Octane stays emulator-only for its RAM: a real Octane has only a 16 KiB window at physical 0 below 512 MiB (section 3.5). Steps 1 to 3 still apply to it and are authentic. What remains declared is the
  byte-order latch and the low-RAM alias.

## 1. The ladder

The final route on every machine. Until a machine's rebuild is complete its working route is [section 1.2](#12-the-near-term-rung-chain-loading-from-the-stock-prom).

| Step | What | Proof |
|---|---|---|
| 1 | Faithful rebuild: SGI's PROM behaviour in Rust, big-endian, built from the shipped binary, a spec in our words and then Rust ([pipeline](prom-rust-pipeline.md)) | Normalised traces equal to the stock run on every channel (device requests, CP0/TLB/cache/sync, RAM stores, serial, persistent stores), an empty divergence list, and a negative test per module: a one-byte change must move the first divergence |
| 2 | The same source built little-endian, plus one declared difference per machine where the reset path must change | The step 1 comparison under the byte-address rule of section 1.1, with the CPU strapped little-endian, and persistent stores equal byte for byte |
| 3 | The ARC library ([section 4](#4-the-arc-library-and-the-bring-up-tool)): the interface NT's `osloader`, `setupldr` and `arcinst` call ([arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md)), linked into the step 2 image behind a build option | With the option off, traces equal step 2's. With it on, the boot check for that machine reaches the desktop with devarc absent |
| 4 | The CPU becomes little-endian by the hardware's own reset latch, and the emulator models the latch | A qtest or iris test of each reset kind (cold re-latches, soft keeps) and the retirement of the emulator-only properties |

The bring-up path (the ARC stage at the reset vector) keeps running while the final route is built, because the desktop checks must stay green, and it stays after a machine's final route lands as the bring-up and diagnostics tool. It is labelled with
its divergences, as the replan requires ([devarc README](../../devarc/README.md)).

### 1.1 Comparing a little-endian build with a big-endian trace

Step 2 compares against the step 1 trace, so a request record is (address, width, bytes in address order). It is not an
integer value. This is the byte-address rule the O2 design adopts ([o2-little-endian](o2-little-endian.md), section 3.2): a
little-endian CPU reaches the same bytes at the same addresses and reads them in its own order, so a 64-bit read comes back
byte-reversed. The comparison is only as strong as that rule. Where a chip's behaviour for a little-endian CPU is unknown (CRIME,
MACE, GBE, Hub and Crossbow 64-bit registers, HEART), agreement shows that our accessors are consistent with the rule. It does not
show what the chip does.

Two further rules keep step 2 honest:

- Formats SGI defined for its own software stay as SGI laid them out: the flash `env` segment, NVRAM, EEPROM words, KLCONFIG
  and the PROM's private tables. A little-endian build then writes the same persistent bytes as the stock one, which the
  persistent-store hash checks, and IRIX could read the same stores. Structures the ARC specification defines for the OS (the
  parameter block, tree, memory descriptors) follow NT's order. That is step 3.
- A discriminating test sits at a non-palindromic site. A word read from flash, a 64-bit register read, a stored halfword: build
  the accessor wrong and the trace must diverge there.

### 1.2 The near-term rung: chain-loading from the stock PROM

A rung sits before step 1: run the stock SGI PROM, and let it boot our code the way it boots `sash`.
The PROM does its own hardware set-up and menu. A small big-endian shim on a disk's volume header stages devarc's layer, and the CPU
comes up little-endian into it with RAM kept. Every mechanism below is a real one, so none of these is an emulator approximation.
The design is [chain-load](chain-load.md); the table gives each machine's route.

| Machine | Working route until the rebuild is complete | Bring-up tool (kept) | Final route |
|---|---|---|---|
| Origin 200, 2000 (IP27); Origin 300, 350 (IP35) | The stock PROM boots the shim. The shim is the installer of the two-firmware model: it writes a dual-order boot block (the entry template of section 11.2.3, big-endian to the stock path, little-endian to ours) and our little-endian entry into free flash, clears bit 15 of the mode word at `+0x64`, and cold-resets (the Hub's `0x81`, or the IP35's equivalent). The flash write is software. That the hardware replays the word is **inferred**; QEMU models it (commit `9da262fdc5c`, landed). Our entry runs devarc's front-end (memory and Hub set-up), then the layer; the PROM's inventory reaches it through flash or RAM, as chain-load designs. Setting bit 15 and resetting returns to IRIX | the ARC stage at the reset vector with `x-cpu-byte-order` | The rebuilt PROM (sections 3.3 and 3.4) built big-endian and little-endian as two firmwares (section 11), stored compressed on the IP27 ([ip27-compressed-prom](ip27-compressed-prom.md)) |
| Indy, Indigo2 | The stock PROM on a modified PROM chip carrying the 25-word hook (the amended hardware-modification rule, [D-0010](../decisions/D-0010-no-hardware-modification-amended.md)), a big-endian stub from the volume header, the real EEROM write and `WR_ST`. iris loads the chip image as its PROM, so it models a modified part, not a patch | none: this route is built (section 3.1) | Rebuilt PROM replaces the chip image and the hook (section 3.1) |
| O2 | A CPU module whose mode PROM says little-endian (an sdz-mods profile; QEMU's `big-endian=off` at power-on models that module variant) and our little-endian PROM rebuild with the layer in its image. The stock big-endian PROM cannot run on a little-endian CPU. Built on the R5000 (`o2-prom-desktop`, the O2's primary check) and the R10000 (`o2-r10000-prom-desktop`) | the ARC stage as the whole flash image | The same rebuild's later steps, and the dual-boot image (section 11.2.2) |
| Octane, Octane2 | The same shape as the O2: a little-endian module variant and a little-endian rebuild of the IP30 PROM. Not started | the ARC stage at the reset vector with `x-cpu-byte-order` and `x-heart-bank-wrap` | The rebuild. The low-RAM alias stays declared (the Octane is emulator-only for RAM, section 3.5) |

The chain loader's shim is the installer and the IRIX to NT switch of the two-firmware design in section 11, built before the rebuilt PROM exists. In the little-endian slot it installs the ARC stage until the rebuilt little-endian PROM replaces it.

### 1.3 The rebuilt PROM's own hand-over (IP27 and IP35)

The little-endian build of the IP27 and IP35 PROM rebuilds takes the ship feature `nt-handover` (`ip27/prom/src/handover.rs`, `ip35/prom/src/handover.rs`; the logic above the board marker is one text in both ports). A big-endian monitor cannot run on a little-endian CPU, so where the PROM would load the base I/O monitor the little-endian build enters the ARC layer instead (IP35: `load_segment`; IP27: after the os-type check in the boot path). It does what the shim and stub did, from inside the PROM:

1. Reads the record page and the layer from the slot the packer wrote into the PROM image itself (below; the Octane's and the Indy's included) and refuses with a console line, staying in the PROM, when there is none, the record is not whole, or the layer's byte sum differs.
2. Takes RAM from the memory configuration the PROM programmed itself (IP27 `MD_MEMORY_CONFIG`, three-bit bank codes; IP35 lanes and swap), the decode of `chainload::{ip27,ip35}::banks`, and refuses when the staging area is not covered.
3. Writes the layer to its staging address through the uncached window after a secondary-cache write-back, writes the same `NTCL` record the shim wrote (so the layer cannot tell the routes apart), records the PROM's own low memory as firmware-permanent, and enters the layer at `0xa0411000`. The other processors stay in the PROM's launch loop; NT's HAL launches each through the PROM's launch call, as IRIX does ([firmware divergences](../status/firmware-divergences.md), item 3).

What it retires, for this route: the shim and stub, the stage's guarded RAM sizing, and the stage's own park-and-release of the other processors. What stays: the layer is still the devarc stage built for the chain loader, and its own device drivers; the record, staging addresses and layer format are unchanged. Not run: no guest has booted this path. The IP35 launch protocol (restart blocks, `PI_INT_PEND_MOD`) is chips' reading of the stock PROM and NT's use of it is **inferred**; that the IP35 flash beyond the payload is free for the slot is **inferred** (the payload ends at `0x1686a8`; the part is at least 2 MiB). The Octane (IP30) has a little-endian reset path and hand-over of its own (`ip30/prom`, feature `nt-handover`: it wraps HEART's banks, brings up the console, stages the layer from a flash slot and enters devarc's `ip30chain` layer; built and run in a Unicorn stand-in, not on QEMU), not the function-by-function rebuild. The Indy (IP22, IP24) has the same for a little-endian CPU whose memory controller is already configured (`ip22/prom`, devarc's `ip22chain`; it places the banks at physical 0, stages the layer and enters it, and refuses a controller that holds no bank, because bringing the memory up from reset is **unknown**), so a cold power-on still needs the stock PROM and the stub; the O2 already carries the layer inside its PROM (section 3.2).

The slot (`tools/pack/layerslot.py` writes it and reads it back; both PROMs read it with the same code). A 72-byte table names up to eight pieces of flash that, laid end to end, hold the record page (`0x200` bytes, balanced, the one the installer would have written) and then the layer: magic `NTLS`, version, piece count, then (flash offset, length) pairs, big-endian. On the IP35 the table sits at `0x1686c0`, after the payload's last word, and the one piece starts at `0x169000`. The Octane's and the Indy's little-endian images hold only their reset path, so their table sits at `0x10000` and the one piece at `0x10100` (the Octane's flash ends the piece below its variable block at `0xf0000`; the Indy's part is 512 KiB), and `ip30/prom/tools/mkflash.py` and `ip22/prom/tools/mkflash.py` write them through `layerslot.py`. On the IP27 the table sits in the 72 bytes between the unpacker's patch and its code (`0x5b1b8`), and `ip27pack.py --layer` puts the pieces into the flash the LZMA streams leave idle, largest runs first: the 72,932-byte layer fits in the roughly 130,000 idle bytes, in at most eight pieces, and the packer refuses an image where it does not. The PROM refuses, and stays in its console, for a table that is not whole, a record whose byte sum fails, or a layer whose length or byte sum differs from the record's. The packed image's unpacker never reads the pieces, so the stock layout of everything else is unchanged (checked by the unpacker's own run in Unicorn over the real free-linked image). Rated: the table and the placement are our design; that no stock reader looks in that flash is **inferred** from the packer's pinned-range list, which is the PROM's own reads of the stock image.

NT's boot variables. The log's format is built and host-tested (`crates/arcfw/src/flashlog.rs`): the node PROM's variable log (chips `platforms/ip27/prom-environment.md`, "Flash log") under the magic `NTVL`, in two erase sectors of its own, so SGI's log stays byte-identical (a test sets every NT variable, compacting, and compares SGI's sectors before and after). It differs from SGI's writer where SGI's loses a variable on a cut: a value is never patched in place, the new entry is appended before the old is cancelled, a torn append is dropped by the next compaction and a sector's header goes on last (a test cuts power after every program byte and erase of a set, compaction included). Names up to 15 characters and values up to 127 fit every variable NT's loader writes; a longer one is refused. The IP27 has no whole free sector pair in its packed image (the stock image fills sectors 0 to 13 and SGI's log owns 14 and 15; a free pair cannot be shown without SGI's payload), so `nodeflash::install::IP27` refuses the log, and its NT variables stay in the Timekeeper NVRAM's own fields and RAM as before (**unknown**: the sectors). The IP35 family has it: `nodeflash::log` places the log in the last two 64 KiB sectors of position 0 (`0x7e0000`, `0x7f0000`), past the 2 MiB code area and clear of position 1 where SGI keeps its variables (**inferred**: the fitted part's sector map is unknown, and the stock-probe identification decides whether it is written at all). The writer is the stage's way-back service, not the HAL, which never erases flash at run time (section 12): the HAL's `HalSetEnvironmentVariable` asks the stage to write `COUNTDOWN` and `FWSEARCHPATH`, and the stage reads the log at the next start. The other variables are rebuilt from the disk at every start. The little-endian flash lane the writer uses is QEMU's reading (**unknown** on hardware, FW-X07), and `origin300-var` proves a node restart, not a power cycle.

## 2. Where each machine stands

| Machine | Firmware that runs today (the working route is in section 1.2) | How the CPU becomes little-endian today | What is faux |
|---|---|---|---|
| Indy (IP24), Indigo2 (IP22) | SGI's stock PROM, patched at load by iris (one reset-path word and a 25-word hook, the image of a modified PROM chip), which loads a big-endian stub and then devarc (the working route, built) | The stub calls the PROM's own flip routine: EEPROM word 0 XOR `0x8400`, then `WR_ST`. The hook catches the little-endian restart | The patch (accepted by [D-0011](../decisions/D-0011-indy-firmware-patch-at-load.md)), the stub, iris's lane mirror (approximation; memory there must be doubleword-invariant, [hand-off](indy-firmware-handoff.md#divergences)), an NT environment block beside the PROM's own store |
| O2 (IP32) | The Rust PROM rebuild (the working route) or, as the bring-up path, devarc as the whole flash image. The rebuild (91 of 91 modules, equal to stock to the menu except the dead 91st, which is not in the image and is checked under Unicorn only, [prom notebook](../notebooks/prom.md)) built little-endian, with a dual image holding both builds ([O2 status](../status/ip32-o2.md)), and with devarc as a segment of its image behind the `arcfw` option (R5000 module: `o2-prom-desktop`, the primary check; R10000 module: `o2-r10000-prom-desktop`) | the module variant, `big-endian=off` at launch (section 3.2) | The PROM itself (CRIME banks, MACE and the SCSI controller are set up by devarc, not by SGI's code), the CPU property, little-endian chipset behaviour (approximation) |
| Origin 200, 2000 (IP27) | The chain loader, the working route, is built and runs on QEMU, on two processors and on two nodes too ([chain-load](chain-load.md)). devarc as the flash image is the bring-up path. The IP27 PROM rebuild has every function the stock run executes from reset to the PROM's last console line (the last 30 still SGI's instructions in assembly), and matches stock's memory requests and console to the first banner line ([status](../status/ip27-origin-200.md)) | The shim clears bit 15 of the mode word and cold-resets (replay inferred, modelled in QEMU). The bring-up path sets `x-cpu-byte-order=little` before the first instruction | The PROM's Hub, Bridge, memory and PCI set-up, RAM size found by guarded reads, the property |
| Origin 300/350, Fuel, Tezro (IP35 family) | devarc in flash (bring-up path). The chain loader is the working route and runs on QEMU: the shim, the stub in sector 0 and the layer in the flash tail ([chain-load](chain-load.md#35-the-origin-300-route)), `origin300-prom-desktop`. The rebuild is in progress: 875 of the 1,464 functions are Rust, rebuilt a function at a time and not yet booted by the checks ([status](../status/ip35-origin-300.md)) | as the Origin 200 | As above, and QEMU overwrites bytes `0x60` to `0xaf` of the image with a configuration record the real PROM builds from board EEPROM |
| Octane (IP30) | devarc in flash (bring-up path until a little-endian rebuild exists). The rebuild's first two parts are done and the third is in progress, 345 functions in all, the hybrid identical to stock through the first 305 (the last 40 are checked by harness scenarios only) ([status](../status/ip30-octane.md)); no little-endian build | as the Origin 200 | As above, and a HEART bank descriptor that only works with `x-heart-bank-wrap` |

## 3. Per machine

### 3.1 Indy and Indigo2

How the Indy is patched today, in two pieces. iris patches the PROM image in memory at load (hash-pinned, 25 words, no PROM
bytes committed) so that a little-endian restart reaches our code instead of the flip. A big-endian stub, loaded by the PROM from
a volume header like any program, stages devarc, moves a RAM bank to physical 0, and calls the PROM's flip routine. The stub
exists because the PROM's ARCS is big-endian and only reachable before the flip. The patch exists because every restart
enters the PROM at its reset vector. Neither piece alone works.

What is known about the latch:

| Fact | Rating |
|---|---|
| The CPU-board serial EEPROM holds the CPU's mode stream. The MC sequences the reset pins, reads three bits for itself (the first is the MC's endian bit) and lets the CPU read its 256 bits. The R4000 takes byte order from stream bit 2 | established as design (MC specification sections 2.9 and 5.6, R4000 manual chapter 9) |
| Every held IP20, IP22 and IP24 PROM, after the reset vector, writes Config, reads it back, tests bit 15 and calls one flip routine only when the CPU is little-endian. The routine reads EEPROM word 0, XORs `0x8400` (bits 15 and 10), writes it back and stores `0x10000` to CPUCTRL0 (`WR_ST`). It has one caller, and it is the only writer of the byte-order bit in the PROM | established (chips `software/firmware/byte-order.md`, six images, listings read) |
| IP22 5.3 Rev E: test at `0xbfc003e8`, flip at `0xbfc01f00`. IP24 5.3 Rev B10: test at `0xbfc003e8`, flip at `0xbfc0a810`, call at `0xbfc003f4` in both | established |
| CPUCTRL0 bit 18 is the MC's little-endian select, bit 16 is `WR_ST`, bit 19 a warm reset. Linux's names for bits 17 and 18 are wrong | established (MC specification section 5.1, NetBSD `imcreg.h`) |
| `WR_ST` restarts the CPU and re-reads the EEPROM while DRAM refresh continues | `WR_ST` and refresh: established. That it re-reads the EEPROM: software expectation. The PROM source shows the intent (chips `d053c6b0`), and no hardware run confirms it |
| A little-endian rebuild must set CPUCTRL0 bit 18 (`LITTLE`) itself. The stock flip stores only `0x10000` (`WR_ST`), which leaves bit 18 clear | inferred (chips `d053c6b0`, `devices/mc`). The requirement is not stated verbatim in the held pages |
| The stock repair path may hang on a little-endian CPU. Its EEPROM accesses use the big-endian address, and `eerom_hold` has no timeout | inferred (chips `d053c6b0`, IP22 reset page). Whether the access faults, is ignored, works, or hangs is unknown |
| Whether `WR_ST` leaves MEMCFG alone. The specification says it resets "most of" the MC | unknown |
| The little-endian restart after a wrong-way flip heals itself: the stock PROM flips the EEPROM back at the next reset | observed (iris), inferred for hardware |
| R5000 and R4600 modules: where they take byte order (R5000 has a BigEndian pin, R4600 manual not held) | unknown |
| The PROM part (mask ROM, EPROM or flash) and the EEPROM's write endurance | unknown |
| HPC3's PROM interface returns instruction bits, not bytes, so instruction words read the same in either order | established (HPC3 specification section 2.6.3.1) |
| A big-endian-to-little-endian flip relies on `WR_ST` reloading the MC's mode bit from the EEROM, since the stock flip stores `0x10000` and so writes `LITTLE` as zero | unknown, the design intent leans toward a reload (chips `7be0c885`, section 7) |
| Main memory is doubleword-invariant for a little-endian CPU: the same bits, a byte at address A^7, a halfword at A^6, a word at A^4 (a doubleword unchanged). Behind HPC3 a byte register is at A^3 and a halfword at A^2 | memory: established at specification level only, not observed on hardware (MC and MUX specifications, R4000 manual byte positions; chips `cfd642ee`, section 7). HPC3: inferred (chips `3abfacfc`) |
| The restart after a flip is not told from a power-on by the reset routine. Status is read once, at the memory-configuration routine (IP22 `0xbfc00f54`, IP24 `0xbfc01074`), to OR in CU1, and no bit is tested | established for both images (chips `64ac73e6`) |
| HPC3 and DMA behaviour for a little-endian CPU beyond that | unknown. iris's `indy/nt` branch (2311cb13d, not on iris `main`) now models doubleword-invariant memory (1996021a0) and steers HPC3 and GIO cycles so a device byte nets to A^3 (1724e4b08, inferred); shoji's stub stages for doubleword-invariant memory (73faed74) |

The hook is the image of a modified PROM chip (the amended hardware-modification rule, [D-0010](../decisions/D-0010-no-hardware-modification-amended.md)), which is the Indy's working route; iris loads that image as its PROM.
Can the hook go? It cannot while the stock PROM is the only code at the reset vector. After the vector's jump, nothing
precedes the Config test and the flip call: no RAM read, no restart block, no marker. A boot shim alone would be thrown back to
big-endian at the next restart. The hook goes when step 2 lands, because our PROM image then holds the reset path. The
stub goes at the same time: a little-endian PROM with the ARC layer loads NT directly. On hardware, replacing the PROM is a part
swap, which the amended rule allows. The owner said on 2026-11-26 to assume the PROMs can be modded as sdz-mods did,
so the Indy's hardware route is open (whether its PROM is socketed is not established here). The divergence list says "PROM image replaced".

The patch is extended to IP22 5.3 Rev E, the Indigo2's PROM (chips `software/firmware/byte-order.md`: the call at `0xbfc003f4`, the routine at `0xbfc01f00`).
The hook is the same 25 words with the routine's address changed, at the same free area (`0xbfc7fa00`, inside the image's 17 KB of zero fill; no `lui` plus
offset reference into it was found in the image, a pattern search, not a proof, and nothing ran on hardware), pinned to that image's blake3. `indigo2-prom-desktop` boots it on iris. Other revisions would need their routine's
address from the same chips table and a free area checked.

Steps and tests:

| Step | Work | Discriminating test |
|---|---|---|
| 1 | Rebuild IP24 5.3 Rev B10 and IP22 5.3 Rev E, reset to the first console line first, as IP27 did | Request traces equal to the stock run in iris. iris is the only target, so agreement shows the same requests to the model and nothing about hardware. It needs iris's bus trace (`iris-bus-trace/1`, branch `land/prom-trace`, `ci_clock` build); stage 1 (reset to the first console line) is rebuilt and compares identical to stock, and stage 2 (to the `Option?` prompt) is partly rebuilt ([status](../status/ip22-indy.md), [ip22/prom](../../ip22/prom/README.md)). RE-4's inputs are still wanted for the later slices |
| 2 | One reset-path difference: the Config.BE test inverted, so a big-endian start flips EEPROM word 0 to little-endian and restarts. The flip routine is reused. The EEPROM then holds the little-endian bit across power cycles | (a) Cold start, EEPROM big-endian: the PROM flips, restarts little-endian and reaches the menu. (b) Cold start, EEPROM little-endian: no flip. (c) Control: the stock PROM, EEPROM little-endian, flips back (observed). The PROM's own NVRAM bytes after a scripted session equal the big-endian build's |
| 3 | Layer behind the build option. The stub, the hook and the NT environment block retire | Option off equals step 2. Option on: `indy-desktop` with no volume-header disk, 10 of 10 boots, and the restart check |
| 4 | Already in iris as a spike: EEPROM word 0 read at cold start and re-read on `WR_ST`, `WRST` not re-reading | A test of each reset kind and of the MC's bit 18 following the EEPROM |

What iris must model, from which evidence: the EEPROM latch and `WR_ST` as above (MC specification 2.9, 5.1, 5.6 and the PROM's
own use), MC CPUCTRL0 bit 18 and CPUCTRL1's HPC endian bit following the EEPROM (chips `devices/mc`, written from the Indigo's MC and still to be matched to the IP22 and IP24 parts), and HPC3's PIO and DMA
byte order for a little-endian CPU (RE-3). iris work stays on spike branches.

At the end of the ladder what stays declared on the Indy: the replacement PROM part, and iris's little-endian lanes until RE-3.
The Indigo (IP20) has the same flip routine at different addresses ([windigo](windigo-nt-platform.md)) and follows the Indy.
The IP28 has no flip routine and an unknown mode source, so it is out of this design.

### 3.2 O2

What is known about the latch:

| Fact | Rating |
|---|---|
| R10000 mode bit 15 (`MemEnd`) is part of a 64-bit word that CRIME reads from a serial ROM on the CPU module at power-on and cold reset. Software cannot change it | established (CRIME 1.5 specification chapter 8 and p. 216 to 219, R10000 manual 8.2) |
| CRIME control bit 8 reports endianness read-only. Bit 11 starts a cold reset, which reads the same ROM again | established |
| R5000: a 256-bit mode stream through ModeIn, with stream bit 8 ORed with a BigEndian pin. The module's wiring and CRIME's `Big_Endian` input are not documented | established for the CPU (VR5000 manual 10.3, 15.11), unknown for the module |
| A third-party mode-PROM emulator project and a hobbyist report for an RM5271 module show a replaceable serial mode PROM | observed for that module, inferred for the owner's |
| Everything behind CRIME is big-endian by wiring. CRIME's revision history lists "Remove Support for Little Endian" | established. What a little-endian CPU gets from CRIME, MACE and GBE: unknown |
| No shipped O2 PROM tests Config bit 15 or writes a mode word | established for the start-up, inferred for the rest of the image |
| CRIME 1.5 has no pin that writes the R10000's mode ROM, and the PROM never writes a byte-order control | established for CRIME 1.5 and the PROM (chips `d053c6b0`, `platforms/ip32/reset-byte-order`). In-circuit rewrite is inferred from the missing pin. Unknown for CRIME 1.1 to 1.4, the `BigEndian` strap and the part fitted |
| What a little-endian CPU sees from CRIME, MACE and the GBE: the same bytes at the same addresses in its own order, CRIME bit 8 following | approximation (QEMU `ip32` page; no hardware source) |
| The model's byte order is a CPU flag where the hardware has ROM contents | model limit: step 4 replaces it, and belongs to the O2 model work |

There is no authentic software route on the O2. The only way to a little-endian O2 is a module whose mode ROM says so, which
is a hardware change. Step 4 here is a declared module population, modelled as a hardware input rather than a CPU flag. The hardware-modification rule as
amended allows it: the owner said to assume the module's mode PROM can be modded as sdz-mods did, desoldering included (D-0010, section 11.2.2). The module photograph that would say whether the owner's module has a replaceable PROM is deferred.

**What `big-endian=off` is.** The O2 checks start the CPU little-endian from power-on, as a launch-time configuration of the processor
module: `-cpu R5000,...,big-endian=off` (the catalogue setting `big-endian` of the QEMU `ip32` page, "CPU byte order"). QEMU reads
it when it makes the CPU, so Config.BE, CRIME's `cpu-big-endian` (control bit 8) and MACE's byte order are right from the first
instruction. Nothing changes it afterwards: `o2-prom-desktop` sends no monitor command that touches byte order and passes no `x-` property,
and `devarc/run-qemu.py` has no flip on the O2 path (the Origin and Octane boards set `x-cpu-byte-order` by monitor, the O2 never does).
A CRIME cold reset would read the same configuration again, which is how a module's ROM behaves. It is the module population, not a flip.

Steps and tests:

| Step | Work | Discriminating test |
|---|---|---|
| 1 | Finish the rebuild. 91 of 91 modules are Rust (the 91st, a dead copy of the platform file, is not in the image and is checked under Unicorn only) and the three comparisons are identical to the first `Option?` on the R10000 offering. Remaining: scenarios past the menu (graphical console, install, boot from disk), the R5000 offering, and iris as the second target | The existing comparer, plus the negative tests. One unexplained first difference from an older capture at request 343,076 is recorded and not investigated |
| 2 | Build `sloader`, `post1` and `firmware` from the same source with the CPU little-endian. The reset path needs no change: the O2 PROM never tests the bit | Section 1.1's comparison on the R10000 offering. Non-palindromic sites: the flash segment headers, a CRIME `ld`, the MACE PCI configuration register. The flash `env` segment must come out byte-identical |
| 3 | devarc's O2 logic runs on top of the PROM behind the option (the plan and what was built are below). Its CRIME bank, MACE ISA, PCI, AIC-7880 and GBE set-up code is not in the layer, because the PROM did them | Option off equals step 2. On: `o2-prom-desktop` (R5000 module) |
| 4 | Replace `big-endian=off` with the mode ROM's contents as a property of the CPU module, latched at cold reset (power-on and CRIME bit 11), kept across soft reset, reported by CRIME bit 8 | qtest: cold reset re-latches, soft reset keeps, bit 8 follows. Retires the setting [o2-little-endian](o2-little-endian.md) section 2 designs |

The QEMU work (`o2.c`, `crime.c`) belongs to the O2 model work. This design asks for it and does not edit those files.

#### Step 3 plan: the ARC layer inside the little-endian PROM

The layer is a segment of the flash image, named `arcfw`, behind a build option. Option off: no segment, no hook, and the firmware
segment is the step 2 build. Option on: Start System (and so the autoboot, which calls it) first offers the boot to the layer.
The layer is not a second PROM and has no reset vector: the PROM's sloader, post1 and firmware run exactly as in step 2.

**What the PROM has already done and the layer stops doing.** CRIME's eight memory banks (`program_banks`, `memory_ok`), taking
MACE's ISA bus and UARTs out of reset and the UART's 8N1 set-up, the AIC-7880 start (chip reset, scratch RAM, the sequencer
program, so `src/aic.rs` and the OpenBSD sequencer table are not in the layer), the target scan, the GBE bring-up
(`src/gbe.rs` is not in the layer), and the flash programming routine that ran from RAM. What the layer keeps, because NT's
contract needs it and the PROM does not leave it: the ARC parameter block, firmware vector, tree, memory list and environment
in NT's byte order (the PROM's tables stay as SGI laid them out), all the RAM the eight banks hold offered to NT in two runs (`crimeram::split`; on main, not run in a guest), the PROM's own base
registers and command for each AIC-7880 (memory base `0x80001000` or `0x80002000`, I/O base unassigned, command `0x46`; the HAL assigns the I/O port) and the controllers put back in reset after the last
read, which NT's driver waits for.

**What the layer calls in the PROM instead of its own** (a table of C functions the PROM passes in, `crates/arcfw/src/promsvc.rs`):

| Service | Replaces | PROM routine |
|---|---|---|
| console (write a byte string, read a byte, is it the display) | the UART polling in `o2.rs` | ARCS `Write` and `Read` on the console files the PROM opened (so `console=g` puts the loader's text on the graphical terminal) |
| disks (list, read blocks) | `aic.rs` | the PROM's tree for the controllers and targets, `dksc`'s open for the unit and its SCSI command layer's READ(10). Not `dksc`'s read: that refuses a disk with no SGI volume header |
| environment (list, set) | the flash `env` segment code in `o2.rs` | the PROM's string table and `setenv`, which rewrites the flash segment with the PROM's own writer. Variables the PROM keeps no field for stay in RAM |
| display (width, height, tile list) | `gbe.rs` | the PROM's display state; with `console=d` the PROM's own bring-up routine runs first |
| cache flush, halt, power down, restart, reboot, enter interactive | `flush_caches` and `exit` of the stand-alone stage | the PROM's cache flush and the five routines its parameter block names, saved before the layer replaces the block |

**Control passes** from `start_system`, after the PROM has printed its Starting up the system message and waited for Esc, to
`arcfw::start`. It looks for the flash segment `arcfw`, copies its body to uncached RAM above the PROM's heap (so the layer runs from
RAM like the PROM's own code and is linked for no flash address) and calls it with the table. The layer builds its tree from the
PROM's disks, reads the boot variables from the PROM's environment, and if `OSLOADER` is not an ARC device path it looks for
the NT layout on the disks (the stand-alone stage's rule) and keeps the result in the environment. With a device path it runs
`osloader` through its own `Execute`. If there is nothing to start, or the loader returns, `start` returns and the PROM tries
its own candidates. The layer's exceptions and the SPB's vectors are the PROM's. The exit routines come back through the PROM,
so Halt, Restart and the rest behave as on the PROM's own boot.

**As built.** `ip32/prom/firmware/src/arcfw.rs` (the table and the hook, about 220 lines), `devarc/src/o2prom.rs` (the layer), `devarc/src/o2tree.rs`
(the tree both O2 front-ends build) and `tools/pack/pack.py --append`. The plan stands. The PROM's `dksc` open had never been driven, which showed that
its controller limit was a second copy of the word the PCI set-up stores. The boot variables are no longer seeded in the image (2026-12-21): the layer derives them from the disk and the PROM's own writer stores them. The earlier "hang" was the layer's six unpaced saves, which read a busy part's header and printed "NO VALID FLASH SEGMENT" (fixed by waiting out the 10 ms program cycle after each save), and the writer's page spacing, under which a page whose last byte is unchanged is started 100 us after the previous one and dropped by the model's cross-sector rule; the checks run at `-icount shift=4` so that spacing exceeds the part's load window (an approximation, [firmware divergences](../status/firmware-divergences.md) item 14). Both modules reach the desktop. The R10000 module's first failures were two bugs in the O2 HAL, not the PROM ([O2 notebook](../notebooks/windo2.md), 2026-11-26).
Evidence is in the [prom notebook](../notebooks/prom.md) entry of 2026-11-25.

At the end of the ladder what stays declared: the little-endian module population, and the byte-address view of CRIME, MACE
and GBE (approximation).

### 3.3 Origin 200 and 2000 (IP27)

What is known about the latch ([byte-order-reset-ip27-ip35](../research/byte-order-reset-ip27-ip35.md)):

| Fact | Rating |
|---|---|
| The R10000 and R12000 load mode bits from the system data bus at power-on or cold reset. A soft reset keeps them. Status.RE reverses user mode only | established (R10000 manual pp. 160 to 165, 256, 336 to 339) |
| IP27 PROM 6.156 reads the 32-bit word at flash `0x64` (node-local `0x10000064`), writes it to Config, reads Config back and compares bits 15:0 and 24:16. A mismatch stores progress code `0xb4` and stops the processor. This is the only Config write in start-up | observed (two disassemblers) |
| Nothing on the cold path touches a Hub register that could carry mode bits | observed |
| The PROM triggers one whole-Hub reset on its first cold pass, after the mode check (a flag word with magic `0x52737430`, then `0x81` to a network-interface reset register). Whether a Hub reset reloads the mode bits | the reset: observed. The reload: unknown |
| The IP27 PROM's menu and the IO6 `flashcpu` tool take mode fields or a raw word, which can have any bit 15. Where the IP27 editor stores its answer was not traced. IO6's table of known configurations has eight rows, all with bit 15 set | observed for the prompts and table, unknown for the store |
| Every shipped mode word is big-endian | observed |
| Which agent drives the pins at reset: a strap on the node board, the Hub or board replaying the flash word, or a writable Config bit 15 | unknown |

What the hypotheses mean for step 4:

| If the source is | The authentic route | What stays declared |
|---|---|---|
| The flash word is replayed at reset | Reflash a little-endian PROM image whose word at `0x64` has bit 15 clear, then reset. Reflashing is a supported SGI operation, not a hardware change | Nothing for byte order |
| A strap on the node board | None in software | A node whose strap reads little-endian, as for the O2 module |
| Config bit 15 is writable | The PROM's own write of the word at `0x64` would flip the CPU mid-run. The R10000 manual says the bits are reset-latched, so this is unlikely and QEMU's model is already the opposite | Not modelled |

Steps and tests:

| Step | Work | Discriminating test |
|---|---|---|
| 1 | Every function the stock run executes to the PROM's last console line is rebuilt (section 2). Then node numbering and boot-CPU election for two nodes (the rebuilt PROM elects the boot CPU and numbers the nodes), the menu, Start System and a standalone image. The IO6 PROM (base I/O monitor) after: it matches stock to its menu and through 47 commands ([status](../status/ip27-origin-200.md)) | The comparer, to each new milestone, on `origin200`, then a two-node `origin2000` |
| 2 | Little-endian build. The word at `0x64` has bit 15 clear. Flash records are read with explicit big-endian accessors. The research note's dual-order reset vector is needed on hardware, where a fetch from flash is not known to be byte-invariant | An LE-strapped CPU reaches the same milestone with equal requests. A big-endian CPU with the little-endian word stores `0xb4` and calls the stock disable routine, exactly as the stock PROM does on any mismatch. Whether the CPU then halts on silicon is unknown, so the test checks the progress code and the routine call only. Both directions must hold |
| 3 | devarc's IP27 logic replaces the ARCS and loader modules. Its Bridge mapping, guarded RAM sizing and slot probing are deleted. The ISP1040 path reuses the PROM's driver (RE-8 asks whether it carries the part's microcode, which devarc cannot supply) | Option off equals step 2. On: `origin200-desktop`, `origin2000-desktop`, restart and boot-variable checks |
| 4 | Blocked on RE-6. Meanwhile the property stays and is labelled | See section 5 |

What QEMU must model, from which evidence: a cold-reset path that reloads the CPUs' mode source and a soft reset that keeps
it, driven by the Hub's own reset registers (Hub port reset bit 0 is cold, inferred, chips `platforms/ip27/power-and-reset-domains`).
The PROM's first-pass Hub reset already restarts the model, so the sampling point exists. The source depends on RE-6. The Hub's
64-bit registers for a little-endian CPU stay an approximation (value-preserving or byte-reversed, the OrigiNT design allows
either).

### 3.4 Origin 300/350, Fuel and Tezro (IP35 family)

What is known ([byte-order-reset-ip27-ip35](../research/byte-order-reset-ip27-ip35.md), chips `platforms/ip35/boot-flash.md`):

| Fact | Rating |
|---|---|
| IP35 PROM 6.210 reads the mode word at flash `0x64` (node-local `0x18000064`), writes Config and compares it as IP27 does | observed |
| `setmodebits` (command `0x177`) rebuilds an 80-byte record at flash `0x60` to `0xaf` and reflashes the node's boot flash 256 bytes at a time. It accepts a raw mode word unmasked, so a stock PROM can write a little-endian word. It writes no Hub register to apply it, and ends "reset required" | observed |
| It refuses board class `0x4000` (the Fuel, which the PROM calls IP34) | observed |
| The board's EEPROM text record carries `CpuCfg0Reg`, and the PROM copies it into the flash record when it builds one | observed |
| The tool edits bits Config cannot show (secondary-cache tap 28:25, 29, 30, 31). Something must feed those to the CPU's mode pins from a store software can write | inferred, and it favours board-side replay (hypothesis B in the research note). A strap plus a PROM check still fits, so the source stays unknown |
| The IP35 PROM never resets on its first pass (the flag test branches to the next instruction) | observed |
| The L1 controller drives per-node reset. Its firmware was read for strings and tables only | unread |
| All 29 rows of the board table have bit 15 set | observed |
| The R10000 latches SysAD[24:0] into Config at cold reset. A soft reset keeps them | established (R10000 manual pp. 160 to 163, chips `348a7751`, IP35 reset-mode-bits page) |
| The Hub (IP27) or Bedrock (IP35) replays the flash word onto SysAD at each cold reset. A board strap is the unknown alternative | replay: inferred. Strap: unknown. No source, binary or manual held excludes a strap (chips `348a7751`) |
| IRIX `flash` keeps a cleared bit 15 on its default path. Only `-f` and `-F` force it to 1 | established for the prompts read in the IRIX 6.5.30 `flash` (chips `348a7751`). The routine that composes `HubModeBits` was not read |
| `setmodebits` stores the node's soft-reset register after flashing and prints "reset required". A soft reset does not reload the mode bits, so the change applies only at a cold reset | established for the store (6.210 handler, step 6) and for the soft-reset rule (R10000 manual p. 163), both in chips `348a7751` |
| The `0xb4` check compares Config bits 24:0 (mask `0x01ffffff`) with the flash word after `mtc0` and `mfc0`. A mismatch stores `0xb4` and calls a routine that disables the CPU | established for the compare and the call. Whether the disable halts the CPU on silicon is unknown |
| No byte-order control is named in the Bedrock headers or the PROM and IRIX code read | Named absence only. An unnamed control is unknown (chips `348a7751`) |

Steps and tests as for the Origin 200, on PROM 6.210, after the IP27 pipeline has run. The QEMU change that the IP35 stage also
needs is not byte order. QEMU overwrites the image's configuration block with a record the real PROM builds from board
EEPROM, which is model-supplied firmware content. The model should instead carry the board's EEPROM text record (`CpuCfg0Reg` and
the other fields chips lists) and let the PROM, rebuilt or stock, build the record. Evidence: chips boot-flash page and its open
question on the board word (RE-7).

Tezro (IP53) and the Onyx 350 add the PIC. The PIC's `sys_end` is a bridge control and independent of the CPU latch
([ip35-nt-platform](ip35-nt-platform.md) section 2.3).

### 3.5 Octane and Octane2 (IP30)

What is known:

| Fact | Rating |
|---|---|
| HEART drives the mode bits at cold reset. Where it gets the word is undocumented and no known HEART bit selects byte order. HEART STATUS bit 8 reads set (big-endian) on the owner's Octane2 | established that the bit reads set (OCTANE Technical Report p. 2-16, a read), unknown for the source |
| MODE bit 23 `COLD_RST` and bit 22 `SW_RST`. Linux restarts an Octane with `COLD_RST`. The PROM sets `SW_RST` and polls. Whether either reloads the mode word | software expectation for the uses, unknown for the reload |
| None of 21 PROM images tests Config bit 15 or writes a mode word. The PROM tells soft reset and NMI from cold by Status.SR | established (listings), inferred absent for the rest of each image |
| HEART STATUS bit 8 (`BIG_ENDIAN`) is only ever read. No PROM image or shipped tree writes it, and the 23 Config reads test no bit 15 | inferred for the "only read" part: a mask scan of the HEART census, not a reading of every caller (chips `d053c6b0`). Whether `SW_RST` or `COLD_RST` reloads the mode word is unknown |
| Below 512 MiB the only RAM is a 16 KiB window at 0, so NT's loader and kernel have no RAM at physical 0 | established for the owner's board |

The Octane is emulator-only for its RAM, not its byte order: a real board has only a 16 KiB window at 0 below 512 MiB. What stays authentic once steps 1 to 3 exist:
HEART's SDRAM and arbitration set-up, the Crossbow and Bridge configuration, the IOC3 UART and the ARC layer with its environment
store would all be SGI's code, proven by traces, with devarc's own set-up code deleted. What stays declared is two things:
the byte-order latch until RE-9 gives a source, and the one write that asks HEART for a bank at physical 0, which only works
with `x-heart-bank-wrap`. The layer must copy whatever it keeps from RAM before that write, as the Indy stub does for its remap.

Steps follow the Origin's. The Octane is last: it already reaches the desktop, and the pipeline reaches the IP30 PROM after
IP27 and IP35.

## 4. The ARC library and the bring-up tool

The ARC services are one library (`crates/arcfw`, renamed from `ntarc`): the 19 loader calls NT's `osloader`, `setupldr` and `arcinst` make, a byte-granular disk layer with MBR, FAT and ISO 9660 readers, an ARC 1.2 configuration tree and memory list, the environment stores and the ECOFF loader. It is linked, not run on its own, and has these users.

| User | What it links | State |
|---|---|---|
| Each little-endian rebuilt PROM | the whole library, as a module group of the step 2 image behind a build option, replacing the PROM's ARCS vector and loader modules. It is not a second PROM | O2 built (`ip32/prom/firmware`, option `arcfw`). Every other machine waits on its rebuild |
| The bring-up and diagnostics tool (devarc, below) | the whole library, with a board front-end per machine that does the hardware set-up the PROM would have done | runs today as the `devarc/` front-ends, on QEMU and iris |
| The Visual Workstation x86 loader (`visws/loader`) | the disk, FAT, ISO 9660 and status modules, with `default-features = false` | built |
| The Indy and Origin HALs (`ip22/hal`, `ip27/hal`) | the environment store (`env`), so NT and the firmware read and write the same variables | built |

**Not portable, or tied to one board.**

| Part | Limit |
|---|---|
| `fw` (the firmware vector's entry points, the system parameter block, entry into a loaded program) | MIPS only, behind the `fw` feature. The HALs and the x86 loader build without it |
| `promsvc` (the table of console, disk, environment and cache routines a PROM hands the library) | written for and used by the O2 PROM only. The IP27, IP35, IP30 and IP24 PROMs have not used it |
| `coff` (the ECOFF loader), `restart` (ARC restart blocks) | MIPS NT's formats. They compile anywhere, and the x86 loader uses neither |
| `env` stores: `Ip27Nvram` (the Origin's M48T35), `NvBlock` (the Indy's page), `O2Env` (the O2's flash segment) | one board each. `Volatile` and the `Store` trait are generic |
| `disk`, `fat`, `iso`, `status`, `tree`, `memdesc`, `stage` | portable (the x86 loader reuses the first four) |

**The device-services table.** The stage reaches its machine only through `arcfw::devsvc::DevServices`: a `repr(C)` table of C function pointers (console, clock, memory map, disks, cache flush, exit) with a magic, a version and its size. devarc's front-ends fill it from their `Platform` drivers (`DevServices::for_platform`). The layer stays an o32 segment, so a 64-bit PROM fills the same table with o32-callable thunks over its own drivers (the owner's ruling of 2026-12-03: the layer is a separate o32 segment for good, since its only caller is NT). `promsvc` is the O2 PROM's older, larger table and is not changed.

The board front-ends are not part of the library: the Bridge, ISP1040, AIC-7880, GBE and Bedrock set-up code lives in `devarc/`. Inside a PROM the PROM's own device code does that work, so the library never needs it.

**Why a library in the image and not a program the PROM loads.** NT's disk keeps its MBR and FAT layout, and the stock PROM reads only SGI volume headers, so it cannot find a layer file on it. The Jazz firmware held its file systems itself. A library in the image also keeps step 2's trace proof intact, since option off is the step 2 build. The chain loader is the exception, by design: under the stock PROM the shim stages the ARC stage from a volume-header disk, and the stage then reads NT's own disk itself. That holds until a rebuilt little-endian PROM carries the library.

The stock PROMs refuse to execute an opposite-endian ELF (the warning string is in the IP27, IP30, IP32 and IP35 images, the comparison itself unread). That is why every route short of a rebuilt PROM starts a big-endian stage (the chain loader's shim) or replaces the PROM (the reset-vector stage), and why the little-endian PROM's loader must accept little-endian programs, which [arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md) already lists as the inverted rule.

What the library loses when it moves from the stage into a PROM: its hardware set-up (the PROM has done it) and, per machine and in time, its own device drivers. The library's disk back end should end up calling the PROM's own device modules, which carry the probing and timing SGI shipped. Whether those modules can serve a byte-granular read through the library is untested, so the stage's drivers stay until a test shows it. Environment stores stay as the replan's section 4.2 has them. The Indy's NT block can retire once the PROM's own EEPROM store is the writer, which the Indy HAL would need to follow.

### 4.1 The bring-up tool

The tool is devarc: the ARC library run without a rebuilt PROM, at the reset vector on QEMU with an emulator property making the CPU little-endian, behind the chain loader's shim, or behind the Indy's stub. Each front-end sets the machine's hardware up itself and starts NT through the library. It is kept for two jobs and is never a route:

- bring-up on a machine whose PROM is not rebuilt, as every first boot of a new machine has been;
- diagnosis. A run with no rebuilt PROM underneath tells a PROM fault from a HAL or driver fault.

Its divergences from SGI's firmware and from hardware are listed in the [devarc README](../../devarc/README.md).

### 4.2 The merge

devarc was once a separate development-only loader with its own small ARC core, a RAM disk and a board layer each for the O2, the Origin 200 and the Indy ([D-0002](../decisions/D-0002-emulator-first-and-devarc.md)), beside the ARC stage that read its disk itself. They are one now. The stage's front-ends and drivers are devarc's boards. devarc's own ARC core and board layers are dropped in favour of the library, which is the crate `arcfw`; the O2 PROM's flash segment and build option carry the same name.

Two files stay in `devarc/` and not the library, which is a host-testable crate with no entry points or board data. `o2prom.rs` is an entry point (startup, linker script, panic handler) built by `devarc/build.sh o2prom`, and uses the library's `promsvc`. `o2tree.rs` is board data (the SGI-IP32 tree, its display words and PS/2 nodes) and moves with `o2prom.rs` when each PROM builds its own tree.

The RAM-disk boot mode is the feature `ramdisk` of the `o2`, `ip27` and `ip22` boards, over the library's `RamDisk`: an MBR image the emulator puts in RAM (the Indy's stub stages it), for a machine with no driver for its controller yet. In `tools/bootcheck` devarc reads its disk by default and `RAMDISK=1` selects the RAM-disk mode. One `devarc` build step and CI job builds every board, the RAM-disk variants and the Indy hook test.

## 5. The latch in the emulators

One model for all machines:

- A machine has one mode word source. A cold reset latches it into the CPUs. A soft reset or NMI keeps what was latched.
- Reset events are the machine's own: power-on, the Indy's `WR_ST`, the O2's CRIME bit 11, the Hub's reset registers, HEART's
  `COLD_RST`. A guest can trigger a reset only where the hardware lets it.
- The R10000 family already takes a `reset-mode` word whose bit 15 is the byte order (QEMU `sgi-cpu.c`). That word is the
  source. The separate `big-endian` flag becomes derived. If this needs a `target/mips` change it goes through the fork's
  core-carry rules, which this design does not assess.

This replaces the emulator-only properties:

| Property | Today | Leaves the routes when |
|---|---|---|
| `x-restart-entry` | Starts CPUs at a RAM entry, replacing the reset vector | The chain loader's modelled cold reset replaces it (section 1.2), or firmware sits at the reset vector (step 3). It is never hardware |
| `x-cpu-byte-order` | Restarts the running machine's CPUs in the chosen order; the bring-up path's restart | The chain loader's flash-word replay is modelled (section 1.2), or the source for that machine is (step 4) |
| `big-endian=off` on the O2 | CPU flag | The mode ROM property |
| iris `prom_patch` and the big-endian stub | The modified PROM chip's image plus staging | Step 2 on the Indy replaces the chip image and the hook |
| `x-heart-bank-wrap` | Octane RAM at 0 | Stays. Declared |

Until evidence names the source, the model takes a labelled board input. For the Fuel and Octane no model of "the flash word is
replayed" should be written ahead of RE-7 and RE-9, because it would invent hardware behaviour. The Origin 200, 2000, 300 and 350 are the
exception: the chain loader needs the replay, so it is modelled (QEMU commit `9da262fdc5c`, landed, with a `strap` setting) and rated inferred (section 11.6, item 8).

The bring-up tool keeps `x-cpu-byte-order`, `x-restart-entry` and `big-endian=off` after the routes stop needing them. They are labelled as the tool's, and no route depends on them.

## 6. What stays declared at the end

| Machine | Declared |
|---|---|
| Indy, Indigo2 | Replacement PROM part. iris's little-endian lanes until RE-3 |
| O2 | Little-endian mode ROM population. Byte-address view of CRIME, MACE and GBE |
| Origin 200, 2000 | If the flash word is replayed, nothing for byte order. Otherwise a little-endian strap. Hub 64-bit register view |
| Origin 300/350, Fuel, Tezro | As the Origin, plus XBridge and PIC little-endian behaviour (rule R of the IP35 design) |
| Octane, Octane2 | The latch and the low-RAM alias |

## 7. Requests to the graphics reverse-engineering notes

Answers go in chips with its grades, from permitted sources only. Needed-by names the step each blocks.

| # | Ask | Needed by |
|---|---|---|
| RE-1 | IP22 5.3 Rev E and IP24 5.3 Rev B10: a second reader's confirmation of chips' pre-flip reading (vector to the `jal` at `0xbfc003f4`), and what the PROM does on the far side of a flip-induced restart. Does it distinguish that restart from power-on anywhere (Status.SR, a RAM flag, an MC register), and does it test or clear RAM and MEMCFG on it | Indy step 2 and divergence items 5, 6 and 10 of the handoff note |
| RE-2 | MC: which resets `WR_ST`, `WRST` and `SIN` apply to (MEMCFG, CPUCTRL0 bit 18, CPUCTRL1's HPC endian bit, DMA state), whether bit 18 reloads from the EEPROM on `WR_ST`, and the EEPROM word map (word 0 bits 15 and 10 and the three leading MC bits, word 17, the R4600 and R5000 variants). Also the part types: the PROM (mask, EPROM or flash, and what HPC3's write-enable is for) and the EEPROM | Indy step 4, and whether a PROM swap is the only hardware route |
| RE-3 | An `hpc3` unit (chips has `hpc3_enet` only): PIO and DMA byte order for a little-endian CPU on the SCSI, Ethernet and serial paths, DMA descriptor words, and the "little bit" in descriptors | Indy steps 2 and 3, iris |
| RE-4 | IP24 and IP22 PROM rebuild inputs: unpack, function list and module map, device accesses per function, test order, memory sizing, cache set-up, console selection, for the reset-to-first-console-line slice first | Indy step 1 |
| RE-5 | O2: the mode ROM word each module type carries, the R5000 stream layout and its EndBit or BigEndian pin wiring, whether CRIME 1.1 wires `Big_Endian`, and which CRIME revision removed little-endian support. Documents only (the module photograph is deferred) | O2 step 4 |
| RE-6 | IP27: which agent drives the mode bits at cold reset. Trace where the PROM's raw-mode-bits editor, `fflash` and `powerflash`, IO6 `flashcpu` and IRIX `flash` store the word, find `get_endian` in the IP27 4.9 to 5.19 images, and read what the whole-Hub reset (`0x81` to the network-interface reset register) resets, including the CPUs. Add any Hub, node-board or service-guide text on reset configuration. Deliver "strap, replay or other" with a grade, and a table of reset kinds (cold or soft) per reset source | Origin step 4 |
| RE-7 | IP35: the same for Bedrock nodes. Read the L1 controller firmware's per-node reset for any mode, EEPROM-record or tap handling, the nested BaseIO image, who reads the board EEPROM text record at power-on and what `CpuCfg0Reg` feeds, whether a flash-and-reset or a power cycle applies a `setmodebits` change, and why class `0x4000` refuses. Also the layout of the board EEPROM text record for the model | IP35 step 4, and removing QEMU's configuration-block overwrite |
| RE-8 | Do the IP27 and IP35 PROMs carry ISP1040 and ISP12160 microcode, and how do they load it (mailbox sequence, checksum)? | Layer disk back end on a real part |
| RE-9 | IP30: the source of HEART STATUS bit 8, what `COLD_RST` and `SW_RST` reset and whether the CPUs re-latch (the PROM routine at `0xbfc30b6c` sets `SW_RST`), and any text on the width or wrap of a HEART bank base field | Octane step 4 and the alias question |

### Answers received

Chips commits `d053c6b0` (IP22, IP32, IP30), `348a7751` (IP27, IP35) and, in the second round, up to `c52e766d`, with the commit that carries each fact. Each answer is partial, so each request stays open. RE-3, RE-4 and RE-8 received nothing.

| Request | Answered in part | Still open |
|---|---|---|
| RE-1 | Both images read Status once, to OR in CU1, and test no bit, so the restart after a flip is not told from a power-on (`64ac73e6`). The flip runs only when Config.BE is clear, so its CPUCTRL0 store at `0xbfa00000` is the correct view on a little-endian CPU and the wrong one on a big-endian CPU (`7be0c885`) | What the PROM does far from the reset routine on a flip-induced restart |
| RE-2 | Indy EEROM word 0 holds the MC endian bit (15) and the R4000 EndBit (10), and firmware can rewrite it through the MC (`d053c6b0`). The BE-to-LE flip relies on `WR_ST` reloading the MC mode bit: unknown, leaning reload (`7be0c885`). Memory is doubleword-invariant (established at specification level only, not observed on hardware; `cfd642ee`). HPC3 sub-word registers sit at A^3 and A^2 (`3abfacfc`) | Whether bit 18 reloads from the EEPROM on `WR_ST`: the PROM source shows the intent, no hardware confirms it. What a wrong-view MC access returns. The three leading MC bits, word 17, and the R4600 and R5000 variants |
| RE-5 | CRIME 1.5 has no mode-ROM write pin (`d053c6b0`; page `platforms/ip32/reset-byte-order.md`, created in `e84aae76`, corrected in `6905425c` and `294160e8`). The R5000 stream is established for the VR5000 and RM5271 and inferred for the IDT R5000 (`3abfacfc`, `8969537e`). "Remove Support for Little Endian" is a design-review action item, not shown done, so CRIME 1.5 behaviour for a little-endian CPU is unknown (`8969537e`). No firmware path sets the next reset's byte order: the R5000 family's `EndBit` is re-read only on a cold `VccOk` reset, and CRIME 1.1 has no mode-stream pin, so that stream does not pass through CRIME. A little-endian R5000-family CPU takes the word at address 0 from SysAD[31:0], so instruction-word pairs are exchanged unless CRIME compensates, which corrects the earlier claim that instruction fetch is unaffected (`c083ed27`) | The module wiring of `ModeIn` and `BigEndian`, and the part fitted. Whether CRIME compensates. Whether CRIME 1.1 wires `Big_Endian`, which revision removed little-endian support, and whether the part is rewritable in circuit. Now the graphics reverse-engineering notes' top priority |
| RE-6 | The R10000 latches SysAD[24:0] at cold reset and a soft reset keeps them (established). Replay is inferred and a board strap is the unknown alternative, disfavoured and not excluded (`348a7751`, `103b4b78`). IRIX `flash` keeps a cleared bit 15 on its default path (`348a7751`). The flash store is at `+0x64` in the record at `0x60` to `0xaf`. The time constant at flash `0x60` has no software reader anywhere in the IRIX tree, which points to a hardware reader of the record (`103b4b78`). A whole-Hub reset restarts the processor that wrote it through the cold path, software expectation, and reloads the mode word, inferred (`618eb695`) | Strap against replay, and the IP27 editor's store. The IP27 `get_endian` routine, which the 4.9 to 5.19 images name and which was not located. The reset-kind table for each source. The IP27 grade is the same reasoning as IP35's, not separately read |
| RE-7 | `setmodebits` soft-resets the node after flashing, and a soft reset does not reload the mode bits, so the change applies only at a cold reset (`348a7751`, IP35). No byte-order control is named in the Bedrock. The L1 firmware sets no mode bits (strings only, `348a7751`) | Whether a Bedrock cold reset applies the flashed word (replay, inferred). Whether the L1 per-node reset handles mode or EEPROM records (controller not read in full). What `CpuCfg0Reg` feeds. The BaseIO image. The board EEPROM text record layout |
| RE-9 | The mode word's source is unknown, HEART is inferred to send it over SysAD and no HEART field controls it. No shipped PROM or tree writes HEART STATUS bit 8 and the PROM never tests it (inferred, mask scan, `d053c6b0`). `SW_RST` re-sends only what HEART holds and nothing sets `COLD_RST`. The boot flash is behind the Bridge, so the PROM cannot supply the first word. The PROM is one big-endian build (`51587d93`) | The source of the bit, and whether HEART's copy is writable. Whether `SW_RST` or `COLD_RST` reloads the mode word. The width or wrap of the bank base field |

Not in RE-1 to RE-9. Whether the stock repair path hangs on a little-endian CPU (section 3.1, inferred, unknown whether it
hangs). The owner should decide whether it becomes RE-10. The O2 control channel's requests are numbered RE-O2-1 to RE-O2-5 and are in section 11.8.

## 8. What can start

- Built: the Indy's route, the chain loader on the Origins and the Fuel (section 1.2, [chain-load](chain-load.md)), and the O2's little-endian rebuild with the layer and its dual image ([O2 status](../status/ip32-o2.md)).
- Built, not yet run: the IP27 and IP35 rebuilds' hand-over to the layer (section 1.3). Both halves read the layer from a slot the packer puts in the PROM image (section 1.3).
- In progress: the PROM rebuilds. The IP27 rebuild has every function the stock run executes to the PROM's last console line; the IP35, Octane and the Indy's second stage are partly done (section 2).
- Blocked on RE: the Indy rebuild's later stages (RE-1, RE-4), any step 4 model of Origin, IP35 and Octane (RE-6, RE-7, RE-9), the Indy's
  step 4 as hardware-faithful iris (RE-2, RE-3).
- Blocked on others: the Indy's bus trace is on an iris branch, not main. The O2 latch belongs to the O2 model work.

## 9. Decisions for the owner

1. **Layer placement.** Settled by the owner on 2026-11-27: the ARC services are a library linked into the little-endian PROM. The chain loader's staging (section 1.2) is the near-term route.
2. **Origin latch before evidence.** Settled by the chain loader (section 1.2): QEMU models the replay of the flash word, rated
   inferred, with a `strap` setting beside it (section 11.6, item 8). `x-cpu-byte-order` stays only for the bring-up path.
3. **Names.** The mode-source properties and the layer's build option.
4. **iris.** The step 2 test loads an alternative PROM image. The current option is a hash-pinned patch of one image. Whether
   iris takes a PROM file is not known here.

## 10. Not verified

- Nothing in this note was run by its author. The Origin replay is inferred. The working-route behaviour in sections 1.2 and 12 comes from the replan and the section 11 pages and was not checked against [chain-load](chain-load.md).
- The QEMU property names and `reset-mode` behaviour come from reading `sgi-cpu.c` and the machine files, not from a run.
- iris facts are from [indy-firmware-handoff](indy-firmware-handoff.md) and the spike note, not from the iris tree.
- Chips was read through a fetched `origin/main`. Its byte-order page is a pattern scan plus hand-read listings, and says so.
- That the PROMs' own device modules can back the ARC layer, and that they carry ISP microcode, are expectations.

<a id="11-dual-boot-prom"></a>

## 11. Two firmwares in one flash

The owner's goal: one machine that starts IRIX (big-endian) or Windows NT (little-endian). The final route on every machine is the same source built twice: the rebuilt PROM big-endian (identical to stock, and SGI's stock PROM until the rebuild is complete) and little-endian with the ARC library linked in, which boots NT as one more thing. Where the PROM can be reflashed in place, the two builds are two firmwares in one flash, as a DEC Alpha has SRM and AlphaBIOS ([D-0031](../decisions/D-0031-two-firmwares-alpha-style.md), amended 2026-11-27). Where it cannot, they are two builds in one image ([D-0021](../decisions/D-0021-one-image-dual-boot.md)). Design only. Names (the switch command, the OS variable) are placeholders for the owner.

### 11.1 The shape

**The rule (the graphics reverse-engineering notes' guidance for the O2 and Octane).** Byte order is latched at reset by the module and is never written by firmware. A launch-time module or ROM variant is authentic. A flip by an emulator property (`x-cpu-byte-order`) is the bring-up path and is labelled as one. A flip by a modelled hardware mechanism (the flash word, the EEROM) is not an approximation, though where the mechanism is only inferred, the page says inferred.

**Reflashable machines: the Origin 200, 2000, 300, 350, Fuel and Tezro.**

1. **Two firmwares and a start-up block.** The flash holds a small block that runs in either byte order (the dual-order block and stub of [chain-load](chain-load.md)), the big-endian PROM (SGI's binary, later our 1:1 rebuild) and the same PROM built little-endian with the ARC library linked in. The little-endian build has every feature of SGI's PROM (menus, command monitor, `hinv`, environment, boot screen, diagnostics) and boots NT as one more thing. Only its screen carries the "powered" badge ([D-0027](../decisions/D-0027-boot-badge-variant-7.md)), so the user sees which side booted. The big-endian side stays exactly SGI's. The block's first words test Config.BE, a CP0 read that is the same in either order, and enter one build or the other.
2. **The setting is the latch.** The stored byte-order setting, the mode word at flash `+0x64` bit 15, picks the firmware after a cold reset, and nothing else holds a copy. It survives a power cycle.
3. **Installed once, from disk.** The shim is the installer, like Alpha's firmware-update floppy. After it, ordinary boots never write flash. Until a machine's rebuild is complete the little-endian slot holds the interim, the ARC stage (section 1.2), and the big-endian slot holds SGI's stock PROM.
4. **Switching, one reset each way.** SGI's prompt takes `boot ... nt`; the little-endian PROM has a matching command that returns to IRIX (names open). Each flips the setting and resets. IRIX to NT clears bit 15, which is program-only. NT to IRIX sets it, which erases the sector with the reset code: the dangerous half, run from RAM ([D-0032](../decisions/D-0032-flash-erase-safety.md)). On a stock PROM the first form can only be a volume-header program named `nt`; on a rebuilt PROM it can be native. Which one the owner meant is open.
5. **A neutral first instruction.** Where instruction fetch from flash is not known to return bits and not bytes, the doubleword at the reset vector must decode as a jump in both orders: each word holds the jump for one order and a harmless instruction for the other. The block is that template ([chain-load section 3.2](chain-load.md#32-the-dual-order-boot-block)). Whether it holds depends on the node controller's reading of a flash doubleword for a little-endian CPU (unknown).
6. **Failure is visible and reversible.** The little-endian PROM always reaches its menu with the way back. A mode word that disagrees with the CPU keeps SGI's check, progress code `0xb4`, and nothing here hides it.
7. **Boot variables are separate.** The big-endian PROM keeps SGI's set untouched. The little-endian PROM keeps NT's set in its own store (the replan's section 4.2). Names that mean the same in both, such as `console` and `TimeZone`, stay shared. The Origin store's format is built and tested, its placement and writer are not (section 1.3, last paragraph).
8. **Room.** Neither family holds two whole builds as SGI stores one. The IP27 has 8,752 bytes free and needs both builds stored compressed, each with its own base I/O monitor, all in node flash. That fits with 87,211 to 93,211 bytes free only when both halves are built alike ([dual-boot-image](dual-boot-image.md), D-0031's second amendment). The IP35 family has 620,888 free, which holds the interim ARC stage today and not a whole little-endian PROM, so it too stores both compressed (estimate, section 11.3).

**Machines with a socketed chip or a module: the Indy, Indigo2, O2 and Octane** keep one image holding two builds of the PROM, a neutral entry, the big-endian build and the little-endian build with the layer, each stored compressed and expanded by the copy-to-RAM step the PROM already makes. The big-endian build is the step 1 build, so SGI's PROM remains the reference for IRIX. Verification is (a) the big-endian path boots identically to the comparison build after the copy, which the existing check "the RAM copy equals the image" already states, and (b) the little-endian path boots NT in QEMU. Rejected: one binary for both orders with runtime accessors, which would no longer match SGI's request traces. The Indy cannot use its own NVRAM for NT's boot variables: the NVRAM is a 256-byte table of fixed fields, `OSLoader` is 18 bytes, and the shortest NT loader path is 47 characters (`scsi(0)disk(0)rdisk(0)partition(1)\osloader.exe`) (chips `platforms/ip22/prom-environment.md`).

### 11.2 Per platform

The Origin rows are the two-firmware design. The Indy, O2 and Octane rows are the one-image design.

#### 11.2.1 Indy and Indigo2 (IP24, IP22); the Indigo (IP20) follows

| | |
|---|---|
| **How firmware picks the order for the next reset** | EEROM word 0, read-modify-write: clear mask `0x8400`, then set `0x8000` (little-endian: MC bit 15 set, R4000 `EndBit` bit 10 clear) or `0x0400` (big-endian). Write-enable, write, poll `SI` (the stock code has no timeout, so add one), write-disable. Then restart with CPUCTRL0 `WR_ST` (`0x10000`), each build using its own MC register view. The write path is established. That `WR_ST` re-reads the EEROM is a software expectation, the stock source relies on it. Whether it reloads CPUCTRL0 `LITTLE` (bit 18) is unknown. `SIN`, the watchdog and a power cycle do reload (established). The stock PROM tests only Config.BE and flips a little-endian CPU back, and reads Status once, to OR in CU1, testing no bit (RE-1). The R4000 and R4400 layout is the known one. R4600 and R4700 are unknown, and an R5000 module's `EndBit` would be word 0 bit 4 if it shares the EEROM, which the stock flip misses (inferred). IP24 5.3 Rev B10 reads word `0x11` for all three (chips `f6323416`, `7be0c885`, `64ac73e6`, `3abfacfc`) |
| **One image holding both?** | **Yes with LZMA or a larger chip; not as shipped.** The entry is the stock reset code (both images start `j 0xbfc003c0`, and HPC3 returns the same bits to either order, established) with the call at `0xbfc003f4` retargeted from the flip to the little-endian build. The four boot-exception vectors (`0xbfc00200`, `0x280`, `0x300`, `0x380`) are shared, so each needs a short stub that tests Config.BE and jumps to its build's handler (inferred). Each build needs its own data, since a string reads byte-reversed across orders. Neither stock image fills the 512 KiB part: the last non-zero byte is at `0x7bd01` in IP22 5.3 Rev E (about 17 KB free) and at `0x7f9f1` in IP24 5.3 Rev B10 (about 1.5 KB free). The stock PROM links at `0x9fc00000` and runs in place, so the big-endian half can be compressed only if our rebuild links it to run from RAM after an inflate, a declared divergence in how it reads its own data. Measured, two compressed builds (little-endian assumed the size of big-endian) fit with LZMA on both (IP24 2 x 238,366 = 476,732; IP22 2 x 199,346), and with deflate only on IP22 (2 x 251,437 = 502,874; IP24 would be 2 x 285,864 = 571,728). The HPC3 supports 2 MiB per chip select, so the other answer is a larger programmed chip, which the amended hardware-modification rule ([D-0010](../decisions/D-0010-no-hardware-modification-amended.md)) allows if the socket takes it (section 11.3) |
| **How the user chooses** | IRIX to NT: the existing stub, a big-endian program on the volume header that the stock PROM boots (`boot -f dksc(0,1,8)stub`, or as `OSLoader`). It does the flip itself. NT to IRIX: the little-endian build's menu item and ARC entry. **The stub must not call the stock flip routine on a big-endian CPU**: that routine stores CPUCTRL0 at the little-endian view (`0xbfa00000`), which is the wrong view for a big-endian CPU, so on hardware its `WR_ST` probably does nothing (inferred from chips `7be0c885`, section 7.1; iris decodes both views and cannot show it). The stub carries its own flip: EEROM through `0xbfa00034`, then one CPUCTRL0 read-modify-write at `0xbfa00004` that ORs in `WR_ST` and `LITTLE` and keeps the other bits, which is right whether or not `WR_ST` reloads bit 18 (inferred). Rule: the flip never stores a bare CPUCTRL0 word. The stock flip stores `0x10000`, which also clears RFE (refresh enable), and the spec does not say whether refresh survives `WR_ST` with RFE clear (unknown) |
| **How the choice survives** | The EEROM is the choice. It survives every reset kind and a power-off (inferred, as a separate part), so the choice sticks until the other flip. NT's boot variables need their own durable home: the stock environment is a table of fixed fields (`OSLoader` is 18 bytes, an NT loader path at least 47 characters) with 8 bytes labelled free at offset 242 inside the checksummed area, and whether IRIX leaves them alone is unknown. A stock PROM put back undoes the choice at its first reset |
| **What the emulator must model** | iris: EEROM word 0 persisted between runs and read at cold start and on `WR_ST`; `LITTLE` reloading selectable both ways until RE-2 settles it; a wrong-view MC access that sets the error bit and does nothing; memory at A^7, A^6, A^4 and HPC3 registers at A^3, A^2. iris's lane mirror and the Indy stub, HAL and devarc change to match. |
| **Discriminating test** | iris: (a) the big-endian half's trace equals the stock trace except the entry word. (b) A cold start with the EEROM little-endian reaches the little-endian menu with no flip; the control is the stock PROM flipping it back (observed). (c) From the stock big-endian PROM, boot the stub, restart little-endian, cycle power, and the machine is still little-endian; the menu item returns to the stock path. (d) With the wrong-view model on, the stub using the stock routine does not restart and the stub's own flip does |

#### 11.2.2 O2 (IP32)

| | |
|---|---|
| **How firmware picks the order for the next reset** | Not by firmware, as far as the held pages show. R10000: a 64-bit mode word in a serial ROM on the CPU module, read by CRIME at power-on and at CRIME cold reset (control bit 11); CRIME 1.5 has no pin that writes the ROM, so software cannot change it (established, chips page `platforms/ip32/reset-byte-order.md`, `e84aae76` to `8969537e`). R5000 family: `ModeIn` stream bit 8 (`EndBit`) ORed with a `BigEndian` pin, re-read only on a cold `VccOk` reset. CRIME 1.1 has no mode-stream pin, so that stream does not pass through CRIME. Module wiring unknown (RE-5) (chips `c083ed27`). CRIME 1.5 has a DCOK output that may feed the R5000's VccOk (inferred), and whether control bit 11 pulses it is unknown. The emulator's `big-endian=off` models the little-endian module variant, which is the authentic route, and is not evidence that the hardware cannot flip the order |
| **One image holding both?** | **Yes with deflate.** The flash is 512 KiB (`0x80000`). Stock uses `0x69588` (431,496 bytes), leaving 92,792, and our little-endian build with the 47 KB layer is about as large again, so two builds uncompressed need about 902 KB. Measured on our builds, the two firmware segments compress to 152,310 and 153,012 bytes (deflate), and the whole dual layout comes to about 368 KB, 70 percent of the part (section 11.3). Built since: the shipped dual image keeps 219,246 bytes erased ([O2 status](../status/ip32-o2.md)). The compressed bodies are expanded where `post1` copies `firmware`. Whether a little-endian CPU's first fetch finds a jump depends on CRIME (unknown, chips `c083ed27`). A separate little-endian build is necessary but not shown sufficient, because CRIME's and HEART's little-endian lane handling is unknown |
| **How the user chooses** | Outside the machine today, from the machine once an extended emulator exists (section 11.8). The route is the sdz-mods CPU PROM emulator with a little-endian profile. As published it has a USB setup menu that stores one profile and sends it at the next cold reset, no jumper and no input from the running O2, and the profile is not a toggle (`docs/research/o2-mode-bits-sdz-mods.md`, `c64a72f`). Phase 1: `setenv` of the OS-choice variable records the request and tells the user to switch the module's profile and power-cycle. Phase 2: an extended emulator with two stored profiles and a serial link from the O2 lets `setenv` select the profile and trigger a power cycle, from IRIX as well as from the PROM. It covers R5000-class modules and not the R10000 or R12000. The image carries both builds and its entry follows Config.BE |
| **How the choice survives** | Nothing for firmware to keep: the module's ROM is the state. Each image keeps its own flash `env` segment |
| **What the emulator must model** | A module property holding the mode word, latched at power-on and CRIME bit 11, kept on soft reset, with bit 8 following it (section 5). For phase 2 a host-side test double on serial port 2 that answers the select commands and writes the property at the next power-up, labelled an approximation (section 11.8) |
| **Discriminating test** | Big-endian-strapped module boots the big-endian image identically to stock; a little-endian-strapped module boots the little-endian image; both with the entry reading Config.BE. Flash-budget check: a build that cannot fit fails the pack step |

#### 11.2.3 Origin 200 and 2000 (IP27)

| | |
|---|---|
| **How the setting is applied** | The flash mode word at `+0x64`, in the 80-byte record at `0x60` to `0xaf`, bit 15, then a cold reset: power-on or an AC cycle, and by the PROM's own expectation the controller's `rst`, the front reset button and the Hub whole-node reset (`0x81`), which reload by replay (inferred). A soft reset and NMI keep the old bits (established). The record's adjust word at `+0x34` absorbs the byte-sum change of `0x80`. SGI's only raw writer is `powerflash` (engineering only, not in the 6.5.7 source), which refuses the local node (unverified). `flash` and `fflash` edit by mask and never touch the endianness field, and IRIX `flash` cannot clear bit 15. The stock PROM never tests Config.BE (chips `f6323416`, `618eb695`) |
| **Both firmwares in the flash?** | **Only with both builds stored compressed.** The code area is 14 sectors of 64 KiB (917,504 bytes) and the stock payload is 908,752, of which 344,599 is the nested base I/O monitor as a gzip stream. Sectors 14 and 15 (the variables and log) survive a code flash. Both builds in one LZMA stream, the little-endian half coded against the big-endian one, each with its own monitor, fit with 87,211 to 93,211 bytes free when both halves are built alike and are 3,939 over when they differ in optimisation level (estimates from measured pieces, [dual-boot-image](dual-boot-image.md)). The menu and command monitor live in that nested monitor, so "every feature" on the little-endian side needs its rebuild, which is the next IP27 PROM job and is not started. Nothing of ours goes on the Origin 2000's base I/O card, whose flash operations must work from both modes. Until the compressed PROM and the little-endian build exist, the interim ARC stage (72,932 bytes) is staged in RAM by the shim across the Hub reset, the proving route only. The block is a five-doubleword template (`mfc0 Config`, mask bit 15, a branch to the big-endian entry, a jump to the little-endian entry, each word repeated in both halves of its doubleword) that runs correctly on a big-endian CPU and under both readings of a little-endian one (derived, chips `f6323416`; run on the host interpreter and on QEMU). The vector table's `j` and `nop` pairs need care, since a pair swapped in order takes the next pair's first word as its delay slot |
| **How the user chooses** | A one-node Origin 200 cannot use SGI's writers, which refuse the local node (powerflash unverified), so the switch is our own flash routine, in the manner of `setmodebits`. IRIX to NT: `boot ... nt` runs the shim's `commit`, a program-only clear of bit 15. NT to IRIX: the little-endian PROM's return command rewrites the sector with the reset code from RAM (an erase, inferred from flash behaviour, [D-0032](../decisions/D-0032-flash-erase-safety.md)). The HAL's restart to firmware passes a switch request in the processor-interface flag (a command, cleared when read, not a copy of the choice) and the little-endian PROM does the write, never the HAL. A request can also ride in the base I/O NVRAM byte at `0x467` (named for "run the PROM big or little endian", read by nothing held) or in the kernel restart marker (cleared at power-off). Neither can change the order |
| **How the choice survives** | The flash word, kept across power-off and applied at the next cold reset only |
| **What the emulator must model** | A mode source read at each cold reset from the flash record's word, soft reset keeping it, a Hub `0x81` as a cold reset, selectable `flash-replay` or `strap` so both outcomes are tested (QEMU commit `9da262fdc5c`, [D-0025](../decisions/D-0025-origin-latch-modelled-as-replay.md)). A second option for the lane reading of a flash doubleword (`swap` or `follow`) so the template runs under both. Flash that programs 1 to 0 without an erase and needs an erase for 0 to 1 |
| **Discriminating test** | The template on a big-endian CPU and on a little-endian CPU under each lane reading: each reaches its own entry. In `flash-replay`: program a little-endian word, a soft reset keeps big-endian, a `0x81` reset gives a little-endian CPU that reaches the console. Setting bit 15 again without an erase must fail in the model's flash. In `strap`: a little-endian word on a big-endian CPU stores `0xb4` and calls the disable routine, with the big-endian PROM otherwise untouched. The round trip IRIX to NT to IRIX to NT in one run, with a power-loss sweep over the switch back |

#### 11.2.4 Origin 300 and 350, Fuel, Tezro (IP35)

| | |
|---|---|
| **How the setting is applied** | The same word at `+0x64` (node-local `0x18000064`), written by `setmodebits`, which takes a raw word unmasked, refuses the local node and the Fuel's board class `0x4000`, and prints "reset required". Its restart is a soft reset or NMI, which keeps the old bits, so the change applies at a cold reset only. The node EEPROM's reference word still says big-endian, and the PROM then prints that the configuration values "did not match" and asks for a reflash; whether that is fatal is unknown. The stock PROMs never test Config.BE (established, chips `348a7751`, `f6323416`) |
| **Both firmwares in the flash?** | **Only with both builds stored compressed, by estimate.** The flasher refuses a code area over 2 MiB. The stock payload is 1,476,264 bytes, with 620,888 free. The interim ARC stage (about 72 KB), a 4 KiB record page and the stock-sector copy (65,536) come to about 142,000 bytes of the 620,888 (estimate, the stage size is the Origin 200's), so the interim fits today. A whole little-endian PROM does not fit the free 620,888 bytes. At the IP27's ratio (0.515 of the payload per half, LZMA) two compressed halves come to about 1,520,000 bytes of 2,097,152 (estimate, nothing measured on the IP35). In the interim layout the stub sits in sector 0 over unused vector-table slots and the stage, record and copy in the tail ([chain-load section 3.5](chain-load.md#35-the-origin-300-route)). The boot flash is up to 16 MB (two 8 MB parts, patent, established), the CPU PROM's variables are in the second part, and the fitted part and the window the PROM can use are unknown. The lane question is the IP27's (`f6323416`), with one stub per boot-exception vector |
| **How the user chooses** | As IP27: `setmodebits` flashes another node only, so a one-node machine needs our own flash routine, IRIX to NT being a program-only change and NT to IRIX an erase of the sector with the reset code. The record in the tail is rewritten at each IRIX to NT switch before the bit is cleared, so a power loss there leaves the CPU big-endian. One-shot requests: the base I/O NVRAM byte at `0x467`, or a record in the second flash part's log, which is reachable before the I/O adapter is found (whether the PROM keeps an unknown record type is unknown). The L1 is unread. Not on the Fuel, where `setmodebits` refuses, until our own routine is shown to work there |
| **How the choice survives** | The flash record keeps the order, and the cold reset applies it. The second flash part's variables survive a code flash (inferred) |
| **What the emulator must model** | As IP27, plus the Bedrock's reset; and the model must stop overwriting bytes `0x60` to `0xaf` with its own record, or the guest-written word never reaches the latch (RE-7) |
| **Discriminating test** | As IP27, starting from the stock PROM's `setmodebits` with a raw word; a soft reset after it must leave the order alone |

#### 11.2.5 Octane (IP30)

| | |
|---|---|
| **How firmware picks the order for the next reset** | No firmware path. The source of the mode word is unknown; HEART is inferred to send it over SysAD and no HEART field controls it. The PROM never tests `BIG_ENDIAN`. `SW_RST` is probably cold-class and re-sends only what HEART already holds, and nothing sets `COLD_RST`. The boot flash sits behind the Bridge, so the PROM cannot supply the first word. Minimal route: a module ROM swap, if bit 15 comes from one (inferred). A socketed part would qualify under the amended hardware-modification rule (RE-9 answered, chips `51587d93`) |
| **One image holding both?** | **Unknown.** The shipped PROM is one big-endian build of 879,312 bytes (6.5.30); the R10000 picks partial-transfer byte positions from the mode bit, so it cannot run as shipped under the other order. The Bridge's flash controller supports up to 2M x 16 (4 MiB) and write enable exists (established), but the fitted part is not identified |
| **How the user chooses** | A launch-time CPU-module variant that fixes the order for a run, which is authentic as a module population. A runtime flip by property such as `x-cpu-byte-order` is the bring-up path and is labelled. A PROM menu entry cannot choose |
| **How the choice survives** | The module variant, set before the run |
| **What the emulator must model** | Nothing new. No latch model before RE-9 |
| **Discriminating test** | The entry picks the build from Config.BE under each `x-cpu-byte-order` setting; nothing about a latch |

**O2 and the hardware-modification rule.** Owner amendment of 2026-11-25: swapping socketed or plug-in parts is allowed (a programmed PROM chip on the Indy, an O2
CPU-module mode-PROM emulator such as sdz-mods'), and board rework such as cutting traces or soldering stayed forbidden until the 2026-11-26 ruling below. The sdz-mods note
(unreviewed) finds no software path on a stock O2. Its emulator replaces the R5000-class module's eight-pin serial mode PROM and
sends a 256-bit stream whose bit 8 is the byte order. It also needs the module's `BigEndian` pin low, which no held document settles.
**Settled 2026-11-26: assume the O2 module's mode PROM can be modded as sdz-mods did.** The part is a soldered eight-pin small-outline PROM (RE-O2-4), so fitting the emulator desolders it, and the owner accepts that (D-0010). The R10000 and R12000 are outside the emulator: its authors say those modules are strapped on the SysAD bus,
which is their statement only and disagrees with CRIME 1.5's serial-ROM design, so the R10000 word's source is design intent
against reports. The Indy's route is a programmed PROM chip, allowed if its PROM is socketed, and no shipped software reprograms an
IP22 or IP24 PROM in place (chips; the part type is unknown). The IP27 and IP35 flash are reflashed by SGI's own tools, so a
rebuilt image there is not a hardware change. The O2's route is a programmer on the socketed part, because no held evidence shows SGI's O2 update path
accepting our image ([o2-flash-install](o2-flash-install.md)).

### 11.3 Flash budgets, measured

Sizes in bytes, measured by compressing the stock images and our builds. For the one-image machines the little-endian half is assumed the size of the big-endian one, which holds on the O2 (151,538 against 152,310 deflated). No decoder, boot block or asset (bitmaps, fonts, chime) is included in the one-image rows, so each total is a floor. Three ways to pack two builds were evaluated for them:

1. **Boot block plus compressed bodies (chosen).** MIPS code compresses about 2 to 1 (deflate 39 to 55 percent, LZMA 29 to 45). LZMA is another 25 percent smaller and needs a decoder of a few KB (not measured).
2. **The little-endian build as a delta against the big-endian build (rejected for code at first, adopted since the second amendment of D-0031).** [dual-boot-image](dual-boot-image.md) measures it with the little-endian code word-swapped and a stream tuned for it: 21 percent saved when the builds are at different optimisation levels, 41 percent when they match, and 83 percent of the data. The first, cruder measurement on the O2 is in `git show 5e1f9a93:docs/designs/authentic-firmware.md`.
3. **Byte-order-neutral data (not measured).** It helps only data, and the code is most of the image.

| Platform | Space | Stock | Layout | Fits |
|---|---|---|---|---|
| IP27 node flash code area, two firmwares | 917,504 | 908,752 | both builds compressed and the start-up block. one LZMA stream with two stop points and a monitor in each half: 1,019,681 at *r* = 1.00 (nothing shared), about 921,400 at 0.79 (both halves built at different levels) and about 830,300 at 0.59 (both built alike), estimates from measured pieces ([dual-boot-image](dual-boot-image.md)). | **Yes** at *r* = 0.59 with 87,211 free, 93,211 once the monitor is rebuilt. **No** at 0.79 (3,939 over) or 1.00. Not as stored today (8,752 free) |
| IP35 node flash code area, two firmwares | 2,097,152 (flasher limit) | 1,476,264 | interim: the stock payload untouched plus the ARC stage (about 72,932), a 4,096-byte record page and the stock-sector copy (65,536): 1,618,828. Final: both halves compressed at 0.515 of the payload each, about 1,520,000 (estimate by the IP27's ratio, not measured on the IP35) | interim yes, 478,324 free. Final yes: 466,111 to 769,045 free by the later estimate from measured pieces ([dual-boot-image](dual-boot-image.md)), where this row's ratio gave about 577,000. The little-endian half alone does not fit the 620,888 free bytes |
| O2 firmware segment (ours), two builds | 524,288 | 431,496 used | deflate 152,310 BE; 153,012 LE with the layer hook. BE `sloader` 16,384 in place, LE `sloader` 10,432, both `post1` 3,724 + 5,194, both firmware, the layer 47,004 (25,253 deflated), `env` and `version` 1,928: 368,237 | yes, 156,051 free (estimate; the built image keeps 219,246 bytes erased, [O2 status](../status/ip32-o2.md)) |
| IP24 and IP22 boot PROM, two builds | 524,288 | 522,737 (IP24 B10), 507,137 (IP22 E) | IP24 285,864 deflate / 238,366 LZMA; IP22 251,437 / 199,346; two builds: IP24 571,728 / 476,732, IP22 502,874 / 398,692 | LZMA yes (47,556 free on the IP24); deflate no on the IP24. Needs the big-endian half relinked to run from RAM |
| IP30 PROM | not identified (up to 4 MiB) | 879,312 | 416,915 deflate / 303,660 LZMA; two builds about 834,000 deflate | unknown part |

The earlier dual-image table (two full builds of SGI's PROM, 978,628 bytes with LZMA on the IP27) was withdrawn by D-0031; its text is in `git show 5e1f9a93:docs/designs/authentic-firmware.md`. The IP27 and IP35 rows above are rebuilt from measured pieces. The Octane's fitted part is unknown, so only its image is measured. Unmeasured everywhere: the little-endian builds' real sizes, the decoder, the assets, and the first-stage code that must stay in place.

### 11.4 What this does to the ladder

Section 1's ladder has four steps and every machine takes all four. On the two-firmware machines step 1 rebuilds SGI's big-endian PROM and the little-endian build of step 2 is the second firmware. Step 3 links the ARC library into that build. Step 4 is the switch of section 11.1: the latch written by the shim, the big-endian prompt or the little-endian PROM, read at the next cold reset. The emulator properties of the bring-up path leave the routes as before. On the Indy, O2 and Octane the ladder is as written.

### 11.5 What the order of work implies

On each machine the path to the final route is: finish the rebuild, build it little-endian with the ARC library, then pack the dual image ([prom-rebuilds](../plans/prom-rebuilds.md#the-path-to-the-final-route) has it per machine). Until then the interim routes of section 1.2 are the working routes. The chain loader comes first on every machine that has a software route, and it already builds this section's layout on the IP35 family with the ARC stage in the little-endian slot: the shim is the installer and its `commit` is the IRIX to NT switch. Built on QEMU: the install and the IRIX to NT switch, and on the Origin 300 the stock-sector copy in the tail, the NT to IRIX rewrite (run from the big-endian shim for now, with a host power-loss sweep) and the `boot ... nt` form. Not built: the little-endian PROM's return command. The Origin 300 is first for the rest, because the interim fits there. The IP27 needs the compressed layout before it can leave the RAM route ([ip27-compressed-prom](ip27-compressed-prom.md)). The O2 and Octane have no chain loader, since a stock big-endian PROM cannot run on a little-endian CPU, so their route is the module variant and the little-endian rebuild. The Indy has the most direct software route and the existing stub, so its dual image comes once its rebuild exists (RE-4 and iris's access trace). The Octane waits for RE-9.

### 11.6 Decisions

Owner decisions of 2026-11-25, given directly:

1. **Sticky, set with the regular PROM commands.** The latch keeps the last-chosen OS across power cycles. On the Indy and the O2 the choice is an environment variable set with `setenv` in the PROM, and the equivalent in the ARC layer's menu on the NT side. On the reflashable machines D-0031 replaces the variable with the `boot ... nt` switch and the little-endian PROM's return command.
2. **The O2 CPU-module mode PROM and the Indy boot PROM count as modifiable,** as sdz-mods did for the O2 (the amended hardware-modification rule).
3. **Codec: LZMA or better.** Wherever a PROM image is stored compressed. Two builds of a PROM sharing what they can is the design for the Indy and O2; the owner ruled out only storing two full uncompressed copies.
4. **Disks: two disks first,** as the baseline every machine supports. An NT disk inside an SGI volume-header partition is the stretch goal.
5. **The OS choice is a live view of the byte-order latch (decided 2026-11-26).** One variable (the name `OSBOOT` and the values `irix` and `nt` are placeholders for the owner) is a view of the platform's latch, not a stored copy. Reading it shows the OS the latch holds. Setting it writes the latch (the Indy EEROM bit, the Origin flash mode word) and resets. `resetenv` returns it to `irix`. A stored copy can disagree with the latch after a lost write or a reflash, and the Indy's NVRAM has no field for a new name. On the Origins this is the `boot ... nt` switch and the little-endian PROM's return command, with the mode word as the view. On the O2 the latch is outside the machine today, so section 11.8 gives the phases. Per-platform detail is in [setup-media-and-disks, section 5.1](setup-media-and-disks.md#51-the-os-choice-one-variable-sticky-set-with-setenv).

Owner decisions of 2026-11-26:

6. **Two firmwares, Alpha-style, on every reflashable machine** ([D-0031](../decisions/D-0031-two-firmwares-alpha-style.md)): the start-up block, the big-endian PROM and the little-endian PROM, installed once from disk, one reset per switch.
7. **Flash-erase safety** ([D-0032](../decisions/D-0032-flash-erase-safety.md)): the shortest erase window, a verified stock copy in flash where it fits, and a warning before install.

Maintainer call, open to the owner's change:

8. **The Origin latch in QEMU:** modelled now, since the chain loader needs it (QEMU commit `9da262fdc5c`, landed), with a `strap` setting beside it so both outcomes are tested. The model is of a hardware mechanism, not a flip by property. Replay is inferred and a strap is disfavoured, not excluded; `time_const` at `0x60` has no software reader, which favours a hardware reader.

Owner decision of 2026-11-27:

9. **The little-endian firmware is the rebuilt SGI PROM built little-endian, with the ARC services linked in as a library** (D-0031, amended): every SGI feature, the "powered" badge on that side only, NT as one more boot target. The ARC stage and devarc stay as the bring-up and diagnostics tool. The single dual-boot image is the same source built twice, compressed.

Owner decision of 2026-11-27, second review ([D-0031](../decisions/D-0031-two-firmwares-alpha-style.md), second amendment):

10. **How the dual image fits** ([dual-boot-image](dual-boot-image.md)): no MIPS interpreter, the little-endian monitor compiled from our own rebuild (the IO6 monitor rebuild is the next IP27 PROM job), nothing of ours on the Origin 2000's base I/O card whose flash operations must work from both modes, our bytes stored however we like once rebuilt, the Indy fitting 512 KiB by keeping only its minimal early code raw, any space technique allowed, no visible decode delay, and no dropping of code a machine never runs.

### 11.7 Not verified

The O2 control channel's own list is at the end of section 11.8.

Sizes in section 11.3 come from compressing the stock images and our O2 builds (deflate and LZMA in Python, zstd cross-check) and from the IP27 rebuild's function list; the IP27 and IP35 two-firmware rows are arithmetic on them. The O2's dual image is built (its row above), but no other platform's decoder or packed image was built or run, and the rebuilt little-endian PROM's switch command does not exist. The Origin 300's ARC stage runs the rewrite from a menu entry and `OSMODE=irix` at a restart on QEMU ([chain-load](chain-load.md#31-what-the-shim-does-in-order)); NT's own request for it is not built. The Indy's wrong-view store, the `WR_ST` reload, the replay, the little-endian build sizes (the IP27 and IP35 rows are arithmetic on the big-endian pieces and the O2's library size) and the neutral vector on every platform except the Indy are inferred or unmeasured, as marked. Also not verified: that `powerflash` refuses the local node; whether CRIME's DCOK output reaches the R5000's VccOk and whether control bit 11 pulses it; whether CRIME and HEART handle a little-endian lane (section 11.2.2); whether the stock flip's RFE clear affects refresh after `WR_ST` (the Indy row); the fitted Origin flash part's erase unit and times.

### 11.8 O2: choosing the byte order from the running machine

Owner direction (2026-11-26): on the O2, `setenv` of the OS-choice variable starts the switch, and the sdz-mods mode-PROM emulator becomes controllable from IRIX and from our
PROM. The channel is an extension of its own firmware and board (`SGI_O2_CPU_PROM_EMULATOR`, commit `810009d1c483`, held in the Library under `prom/sdz-mods/`), not a clean-room replacement, and the owner ruled to treat its licence as fine. We attribute sdz-mods in the extended files and
the README. The ruling is our policy and not a grant from sdz, whose repository carries no licence, so one message asking sdz to confirm permission costs little and is also how an
upstream merge of the protocol would start. Design only; nothing was built, flashed or measured.

For sdz-mods, "observed" means read in their published schematic and firmware text, not built or measured.

#### What the emulator offers today

| Fact | Rating |
|---|---|
| The board's only connection to the module is one eight-pad footprint: data (the board's only output), clock, output-enable and chip-enable (inputs), supply and ground; two pads are left unconnected (`1.SCHandBRD/O2_CPU_PROM_EMULATOR_FFC_A00.sch`) | observed |
| The firmware reads clock (RP2040 GPIO 17) and output-enable (GPIO 18) and drives data (GPIO 16) through a direction-controlled level shifter (GPIO 11). The chip-enable net reaches GPIO 19 through a level shifter and the published firmware never reads it | observed |
| The board draws its power from the supply pad; the USB cable is optional (README) | observed |
| One active record in one sector of the board's own flash holds one CPU type, one profile and one custom stream per type (`prom_cfg_t`, `save_cfg_to_flash`). There is no second slot | observed |
| In the default polled mode the main loop checks output-enable first, preloads bit 0 when it falls, streams when it rises, and runs housekeeping and the serial menu only while it is high (`main`, `USE_IRQ_MODE` 0) | observed |
| The only console is USB CDC (`pico_enable_stdio_usb`); no hardware UART is set up. The schematic draws RP2040 GPIO 11, 16 to 19, 26 and 28 only, so every other GPIO is unconnected on the board as drawn; the layout is not held, so which spare pads are routed is unknown | observed, unknown |
| What drives output-enable and chip-enable on the module (a CPU pin, a reset line, glue logic or a tied level) | unknown |

What the O2 can drive from software, from chips:

| Fact | Rating |
|---|---|
| CRIME has no general-purpose output in its register map (the rendering-engine chapter of the specification is an empty stub, so this is the map as transcribed) | established |
| MACE: red and green LED enables (bits 5:4) and the NIC line's drive and sample bits (bits 3:2) in the miscellaneous control register at `+0x310008`; two 16550 serial channels, whose test bases in the diagnostic are `0x390000` and `0x398000` (roles inferred); a parallel port; PS/2; one I2C block; no USB block among its eight register windows | established, inferred |
| A software cold reset is CRIME control bit 11, which the shipped hard-reset routine stores as `0x800` | established |
| CRIME 1.5's cold reset (bit 11) leaves `DCOK` asserted, so as far as the specification shows the processor's power-OK input stays high and it does not re-read its mode stream. CRIME 1.1 is unknown, and which net drives the R5000's `VccOk` is unknown (chips `platforms/ip32/cpu-module-connector.md` at `d87503c6`) | established for 1.5; unknown otherwise |
| The only restart known to re-read the mode stream is a power cycle. Repeated bit-11 resets as a trigger are unverified | established for the power cycle (manual and code); unverified for repeated resets |
| The machine powers itself off (`cpu_powerdown`) and wakes from a calendar alarm: `set_autopoweron` fills in only the hour and minute, ignores seconds and matches any date, so the wake is at the next matching minute, up to a day later | software expectation (code) |
| The front-panel reset button cuts power and restores it at once (owner's guide glossary). That this drops the module's `VccOk` is inferred | established for the cut; inferred for `VccOk` |

#### The candidate channels

| | Wires added | Direction | IRIX can use it | Our PROM can use it | Depends on |
|---|---|---|---|---|---|
| **A. Reset-pulse code** on the existing output-enable net: the O2 issues a short burst of cold resets, the emulator counts output-enable falls inside a time window | none | O2 to emulator, a few bits | no: only code that runs right after a reset can make the burst, so IRIX leaves a note for the PROM to act on | yes, in its first stage | repeated bit-11 resets re-reading the stream, which is unverified (and the power cycle is the only known trigger, so no burst is known to work); a place for the note that IRIX can write (unknown) |
| **B. One serial control line** (RTS of port 2) to a spare emulator input | one wire, a clamp, a new input pad | O2 to emulator, one bit with pulse widths | partly: RTS only, by `TCXONC` 2 and 3 on a `ttyf` open; DTR has no route; whether a user's `TCXONC` reaches the driver is untraced | yes | a routed spare pad; the lines are now known to reach the connector (RE-O2-5 answered) |
| **C. Serial data link**: O2 serial port 2 transmit and receive to a UART on the emulator | a cable from the rear port to the board, an RS-232 level transceiver on the board | both ways, acknowledged | yes, any program that can write a tty | yes, the PROM's console driver drives port 1 and port 2 is the same 16550 (inferred) | a revised board; the connector's signal levels (RE-O2-5) |
| Rejected: a tap on an LED, the NIC line or I2C | solder wires to the motherboard, riser or front panel | | | | board rework, which the hardware-modification rule forbids |
| Rejected: USB from the O2 | | | | | no USB host in MACE (established) |
| Rejected: the parallel port | a 25-way cable for one bit | | | | works, and is worse than C |

**Proposal.** The target is C. A is set aside: the trigger is a power cycle, and no pulse train of cold resets is known to re-read the stream. It also needs a mailbox on the O2 that IRIX writes and the PROM reads, which is a stored copy, and it is one-way and unacknowledged. What it gains is no cable and no board change, so it waits until a repeated-reset trigger is shown to work. B is dropped: it needs the same board revision as C, and its one line (RTS) carries less than the text protocol.

C is the least invasive route that gives what the owner asked. Nothing on the O2 is cut or soldered beyond what fitting the emulator already needs, the cable plugs into an existing RS-232 DB-9 port the O2 already drives, and the reply lets the PROM wait for an acknowledgement before it powers off. It keeps the owner's rule that the variable is a live view with no stored copy on the O2: the selected profile lives in the emulator's flash, a read of the variable is the byte order the CPU reports (Config.BE), and a write sends the select command and then powers the machine off with an alarm one minute ahead. IRIX needs a small program to do the power-off, since no user command for the kernel's power-off and alarm routines is held (unknown).

#### The protocol (our own, placeholder name MSP)

The protocol is ours; sdz-mods' firmware is the starting code, not the specification. The shape, with the exact bytes to be fixed before any firmware change:

- **Slots.** The emulator holds two complete mode streams, slot 0 for IRIX (big-endian) and slot 1 for NT (little-endian). Each is set up once through the existing USB menu. The active
  slot is stored in the emulator's flash and used at the next stream request, so it is sticky across power-off, as the owner requires.
- **Commands** (one text line each, so `echo` works): select a slot, read the active slot and the stream's byte-order bit, read the firmware version. A reply line follows each:
  `OK` with the value, or `ERR` with a reason. A select of an empty or invalid slot is refused. An unknown line is ignored.
- **Order of events.** The emulator changes its slot in RAM, writes its flash while output-enable is high and no stream request is pending (a sector erase runs with interrupts off and
  would miss one), then replies. The O2 powers off only after the reply.
- **Transport.** Port 2 at 19200 8N1, the rate the PROM already uses on that port (a placeholder until the emulator's UART is chosen). The data lines carry the text; RTS may be
  a strobe, but nothing depends on it.
- **Recovery.** The USB menu and the board's switch (the existing boot-select button) always work, and a damaged flash record falls back to slot 0. A request that does not take
  effect is visible: the PROM compares Config.BE after the power-up, tries three times, and prints that the emulator did not change the order.

#### What changes in sdz-mods' tree

| File | Change |
|---|---|
| `7.FIRMWARE_SRC/O2_CPU_PROM_EMULATOR.c` | `prom_cfg_t` gains a second stored profile and the version number moves, with the old record loading as slot 0; `cfg_valid`, `load_cfg_from_flash`, `save_cfg_to_flash` and `apply_cfg` take a slot; a hardware UART is set up in `setup_pins`; a new line parser runs beside `process_serial` in the housekeeping part of `main`; the USB menu gains `select` and `slot` for people; `print_status_banner` shows the slot; a build option adds the pulse decoder at the point in `main` where an output-enable fall is seen |
| `7.FIRMWARE_SRC/CMakeLists.txt` | link the SDK's UART library |
| `1.SCHandBRD/O2_CPU_PROM_EMULATOR_A00.sch` and `4.BOM/` | a new board revision with an RS-232 level transceiver, a connector and two spare RP2040 pins; the footprint cable is unchanged |
| `README.md` | the new connector, the protocol, the attribution |

#### Phases

**Phase 1: works today, with the stock emulator and no hardware change.** `setenv OSBOOT nt` on the O2 does this and nothing else:

1. If the CPU already runs the requested order, say so and stop.
2. Otherwise record the request in the PROM's own variable store, and print: the machine runs big-endian; Windows NT needs the CPU module's mode PROM set to little-endian, which the
   firmware cannot do; set the module's little-endian profile (on the sdz-mods emulator, over its USB menu, which works with the machine on or off), then power-cycle the machine.
   A warm `init` is not enough. CRIME 1.5's cold reset (bit 11) leaves `DCOK` asserted, and only a power cycle is known to make the CPU re-read its stream (chips
   `platforms/ip32/cpu-module-connector.md`, RE-O2-2).
3. Do not reset. A reset, bit 11 included, would return to the same order.
4. `printenv OSBOOT` still shows what the CPU runs, and adds one line while a request is pending. At each start the PROM prints a banner line while the request disagrees with the CPU, and
   drops the request once they agree. `unsetenv` and `resetenv` drop it. The request is a note for the user and the banner, and no boot decision reads it.
5. The "Start Windows NT" menu item does the same. A stock module that has no emulator gets the same message, because the PROM cannot tell the two apart (no readback exists).
6. In QEMU the harness sets the module property and power-cycles, which models the module's profile switch.

**Phase 2: the extended emulator.** The firmware and board changes above. `setenv OSBOOT nt` then sends the select command on serial port 2 and waits for the reply. With a reply, the
PROM sets the calendar alarm for the next minute, powers the machine off with `cpu_powerdown`, and checks Config.BE after the power-up. The alarm matches only hour and minute, so a
wake one minute ahead works only if the power-off finishes inside that minute; otherwise the wake comes up to a day late. The PROM writes the alarm fields itself, as the kernel's
`set_autopoweron` does (whether the stock PROM has such a routine is unknown). With no reply inside two seconds it falls back to the phase 1 message, so one variable works on every
O2. From IRIX the same action needs a small program that sends the select and then calls the kernel's power-off and alarm routines; no user command for them is held (unknown).
A plain `echo SELECT 1 > /dev/ttyd2` followed by `reboot` does not work: the kernel's reboot goes through the PROM's reboot entry with no reset, so the stream is not re-read. The write
goes to the emulator's flash; no copy of the choice is kept on the O2.

The flow assumes the emulator is still powered at the wake. It draws power from the module's supply pad, and whether that supply stays on through a power-off is not documented, so
this is the first thing a hardware check must settle.

#### What QEMU models

The module property already stands in for the emulator's active profile. Phase 2 adds a host-side test double on serial port 2 that answers the commands and writes the property at the next
power-up. It stands in for the extended emulator module, a part a stock O2 does not have, and its serial protocol is our own (placeholder).

#### Tests

- Phase 1, in QEMU: `setenv OSBOOT nt` leaves the order alone, prints the instruction, records the request; the next start prints the banner; setting the property and power-cycling clears it.
- Phase 2, in QEMU with the double: `setenv OSBOOT nt` reaches the little-endian menu; `setenv OSBOOT irix` returns to IRIX; a double that never answers gives the phase 1 message.
- Firmware, on a board (a hardware check the owner has to approve): the stream the extended firmware sends for slot 0 equals the stock firmware's for the same profile, bit for bit, and
  a select between two power-ups changes only which stream follows.

#### Requests to the graphics reverse-engineering notes (O2 channel): answered

Answered at chips `d87503c6` (the cpu-module-connector and rear-serial-ports pages), from permitted sources, documents only. They extend RE-5 and the open items in section 7.
The five requests asked about the mode-PROM pad wiring (RE-O2-1), whether `DCOK` pulses on control bit 11 (RE-O2-2), a signal list for the module connector (RE-O2-3), the mode PROM part (RE-O2-4) and the rear serial pins (RE-O2-5). The question table is in `git show 5e1f9a93:docs/designs/authentic-firmware.md`; the answers follow, and say which part stays open.

#### Answers (chips `d87503c6`)

- **RE-O2-1 and RE-O2-3, partly answered.** Pad 1 is ModeIn and pad 2 is ModeClock (both inferred). Pad 3 is output enable, active high, and must go active by the `VccOk`
  rise; its net is unknown, and so is pad 4 (chip enable). Pad 5 is ground (inferred) and pad 8 is supply, voltage unknown. On the XC1700E pinout pads 6 and 7 are the cascade output
  and the programming voltage (inferred from pin order); on a module their nets are unknown, and they are not free wires. No held document lists the module connector's signals.
  The chips page lists what the connector must carry, inferred from the pin lists.
- **RE-O2-2, answered.** CRIME 1.5: a cold reset leaves `DCOK` asserted, and only a power-on asserts it (established, from the specification's text). CRIME 1.1 is unknown, and
  so is whether `DCOK` reaches `VccOk`. Repeated bit-11 resets as a trigger are unverified. The writers of bit 11 are the PROM's hard-reset loop at flash `0xbfc00754` and libsk's
  routine behind the ide `reset` builtin; the IRIX kernel has none (Linux's ip32 reset does store it). Only a power cycle is known to re-read the stream.
- **RE-O2-4, answered.** An eight-lead small-outline part, soldered with no socket, under an SGI label: `1455-003` on the R5000 module, `1562-001` at U5 on the RM-series module
  (observed for package and label). The pad order matches the XC1700 family, the likely shape (inferred). Manufacturer, part number, programming type and supply voltage are unknown.
  Fitting the emulator therefore means soldering to the module; the owner's ruling, "assume we can mod both like sdz did", covers it.
- **RE-O2-5, answered.** The rear ports are 9-pin D-subs with the PC RS-232 pinout, all nine pins: 1 DCD, 2 RD, 3 TD, 4 DTR, 5 ground, 6 DSR, 7 RTS, 8 CTS, 9 RI (established).
  They are not DIN-8. Levels are RS-232 class (established); line-driver parts and measured swing are unknown. Port 2 is the second 16550 at `0x398000`, `ttyd2` in IRIX and
  unit 1 in the PROM, which drives it at 19200 8N1 with DTR and RTS raised (established for PROM 4.18). In IRIX 6.5.7 the driver sets DTR and RTS at port start, and a hangup close
  clears both (not when `console` starts with `d`). RTS alone can be toggled by `TCXONC` 2 and 3 on a `ttyf` open; DTR has no on-demand route. Whether a user's `TCXONC` reaches
  the driver unchanged is untraced. The 6.5.22 and 6.5.30 drivers were not read.

Not verified here: that the emulator stays powered through a power-off (its supply is the module's pad, and the pad's supply is not documented); that a power-off with an alarm
wake gives a cold start of the module; that the front-panel cut drops `VccOk` (inferred); that repeated bit-11 resets re-read the stream; that the pad 3 net is reset-derived; that
port 2 is free for the emulator; that IRIX leaves `ttyd2` unused (no `getty` on it by default is a recollection); and everything about the extended board. A scope capture of `VccOk`,
`DCOK` and the mode clock across a power cycle and across a bit-11 write on a real module would settle most of these. It is a physical test and needs the owner's agreement under the
repository's rules, which this design does not assume.

## 12. Boot experience

Owner goal: the best boot experience, with no extra reset each time NT boots. The fact that bounds it: these CPUs fix their byte order at reset, so changing OS always costs one
reset. The design makes that reset happen only when the OS changes, as early as the machine allows, and with no second full boot where hardware allows it. Design only apart from the O2's badge ([O2 status](../status/ip32-o2.md)): nothing else here was
built or run, and no hardware was touched. Placeholder names as in section 11.

Five rules, from which the per-machine choices follow:

1. **The latch is the only state** (section 11.6, item 5). Nothing below keeps a second copy of the OS choice.
2. **Switch from the OS being left.** A restart tool in NT, a command in IRIX or a PROM menu item sets the latch and resets once. The reset is that OS's shutdown, so the user sees one
   boot (the other OS's) and not a boot, a menu and a second boot.
3. **The first code decides.** The byte-order decision sits in the first instructions after reset, before any memory test, device probe or menu (section 12.2).
4. **After a switch, skip only what the old half has just done,** and only where our half runs it. The stock-identical big-endian half keeps SGI's full path.
5. **Authentic resets only.** No emulator property, no CPU restart that the hardware does not have. Where the hardware has no such reset, the design says so and does not invent one.

The routes of section 1.2 are the interim and the layouts of section 11 are the final route, so each claim below says which it belongs to. On the Origins' working route a real machine would run the stock PROM and a big-endian shim first, then reset (the chain loader of section 1.2), and NT's own Restart returns to big-endian and repeats the shim. The Indy's cost today is in the table below.

### 12.1 Staying on NT costs no extra reset

The latch is sticky where its store survives a power-off: EEPROM word 0 (Indy), the flash mode word (Origins) or the module's mode ROM (O2). Power-on after NT then starts the CPU little-endian, and our code is what it finds at the reset vector, if the firmware lets it stay that way. NT's own Restart stays in NT whichever way the reset class falls: a reset that re-latches reads the same little-endian bit, and one that does not keeps the order (a soft reset keeps it, established).

| Machine | Working route (section 1.2): what runs at power-on after NT | Final route: dual image or rebuild | Does big-endian code run first? |
|---|---|---|---|
| Indy, Indigo2 | The stock PROM on the modified chip. The stock reset code runs up to the hooked call at `0xbfc003f4`. After a power-off RAM is empty, so the hook finds no marker and calls the stock flip, which returns the CPU to big-endian: the whole stock path, the stub, a second flip and `WR_ST`. **The order is not sticky across power-off on this route** (divergence 3 of the [hand-off](indy-firmware-handoff.md), observed in iris). NT's own Restart is fast: `WR_ST` with RAM kept, the hook finds the marker | Our programmed chip image (the dual image or the little-endian rebuild): the call at `0xbfc003f4` is retargeted from the flip to the little-endian build's entry, so power-on after NT runs the little-endian build with no stub and no flip. The stock reset code before it (the vector `j 0xbfc003c0`, the Config write and the Config.BE test at `0xbfc003e8`) is neutral: HPC3 returns the same instruction bits to either order (established). A stock chip put back flips the CPU to big-endian at its next reset (observed in iris) | Primary: yes, the whole stock big-endian path after a power-off, and none on a restart. Later rung: no, about a dozen neutral instructions of SGI's reset code, then our build |
| O2 | The little-endian rebuilt PROM (a single-order flash image) on a module whose mode ROM says little-endian: `sloader`, `post1`, `firmware`, the five-second wait for Esc, Start System, the ARC layer segment, `osloader`. The shipped PROM tests no byte-order bit (established), so there is no decision at all | The dual image: the neutral entry runs first, and whether a little-endian CPU's first fetch finds its jump depends on CRIME (unknown, chips `c083ed27`) | No. A single-order image holds no big-endian code |
| Origin 200, 2000 | The stock PROM is in flash but does not run. The boot block at the reset vector is the entry template (five doublewords; `mfc0 Config`, mask bit 15, branch to the big-endian entry, else jump to the little-endian entry). The mode word at `+0x64` has bit 15 clear, so the CPU is little-endian, and the template jumps to our little-endian entry, devarc's front-end (its own Hub, Bridge and memory set-up with guarded RAM sizing, no full memory test), then the layer. The stock PROM's first-pass whole-Hub reset is not run | The little-endian PROM runs: SGI's start-up path built little-endian, with the ARC library, so NT boots through the full pass (the Hub reset and the memory test) unless a mark skips it (section 12.3) | No. The template is the same words under both orders (derived, not run, chips `f6323416`). The big-endian PROM body is not entered |
| Origin 300, 350, Tezro | As the Origin 200 (the front-end for IP35). The Fuel is out: `setmodebits` refuses its board class and its reset order is unread | The little-endian PROM runs its own early path (the Config write at flash `0x6ac`), in the 2 MiB code area | No, as above |
| Octane, Octane2 | The same shape as the O2 (a little-endian module and a little-endian rebuild); not started, and the first-fetch path is unknown: the boot flash sits behind the Bridge, so no PROM word can be the neutral first instruction (section 11.2.5) | Unknown | Unknown. Nothing can be said before RE-9 and the fitted part are known |

If the Origin's order comes from a strap and not a replayed word (hypothesis A, section 3.3), a little-endian word on a big-endian CPU stops at progress code `0xb4`, and nothing in this
section changes: the template jumps to the big-endian half and SGI's check fires. That failure is visible and safe.

### 12.2 The decision comes first, and where it sits

Where the byte-order decision falls on each machine, and how much of the stock path lies behind it. Instruction counts for the IP27 and IP35 are from the stock PROM's captured runs on the
model; the decision points are first-run translation blocks added up to the Config write, with loops counted once. All are counts of model instructions, not time.

| Machine | The decision | Instructions from reset to it | The path behind it (model instructions) |
|---|---|---|---|
| Indy | Config.BE test `0xbfc003e8` (IP22 and IP24 alike), flip call `0xbfc003f4` | about a dozen (the jump, then ten instructions from `0xbfc003c0` to the test; address distance, not traced) | no PROM trace held, so unknown (RE-4) |
| O2 | none in the shipped PROM; a dual image's entry template is the first few words | a handful | stock 754.4 million to the first `Option?`, the little-endian rebuild 759.2 million (console=d, R10000 offering, [prom notebook](../notebooks/prom.md)) |
| Origin 200, 2000 | Config write at flash `0xc84` | about 100 (404 bytes of blocks, `ip27/prom/executed.txt`) | 495.9 million to the end of `Discovering local IO`, 1,071 million to the last line of the CPU PROM, of which the full memory test (`Testing/Initializing all memory`) is about 218 million (one processor) |
| Origin 300, 350 | Config write at flash `0x6ac` | about 100 (412 bytes of blocks, `ip35/prom/executed.d/s1.txt`) | 2.57 billion on processor 0 to the first banner line (two processors; the secondary-cache passes and the counter polls dominate) |
| Octane | none held | | |

So the decision is about a hundred instructions in on the Origins and fewer on the Indy, against a path millions of times longer behind it. A switch that happens at the decision wastes
nothing. What decides whether a switch wastes a pass is where the request is made, and there are two cases:

- **A: switching from a running OS (rule 2).** The reset ends the old OS's shutdown and the next OS's PROM runs its normal path once. Nothing is wasted. On the Origins the
  request is read in the first instructions of the little-endian half (section 12.4), so a switch out of NT never reaches memory set-up in the wrong order.
- **B: the machine was powered on in the wrong order, or the user asks from the PROM menu.** The PROM has already run to the menu, because the menu and the Esc wait come after
  memory and device set-up, and no input path exists before them (the console comes up after discovery on the Origins and after POST on the Indy and O2). One pass is spent, and the
  switch then costs the reset and the other half's pass. The sticky latch keeps case B rare: it needs a deliberate switch from the menu, or a power cycle on a machine whose latch was
  lost (a stock chip put back, a reflash). A hotkey sampled by the boot block is rejected: there is no console that early.

### 12.3 Fast paths, per machine

Chosen as the fastest authentic route per machine, with what the next pass is allowed to skip.

**Indy: `WR_ST`.** The CPU-only reset in both directions. The restart is not told from a
power-on by the stock reset routine (established), so the stock big-endian path repeats its whole POST, and that is the pass NT to IRIX costs on either route. Into NT the working route already
has the fast restart: before `WR_ST` the writer leaves the hand-off block the hook uses (magic at physical `0x60000`), and the hook finds it with RAM and MEMCFG kept (observed in iris, unknown
for MEMCFG on hardware: the specification says `WR_ST` resets "most of" the MC). What the hook route lacks is stickiness over a power-off, because the marker lives in RAM. The programmed chip
image of the final route closes that: the latch is already little-endian at power-on and the little-endian build runs directly. It may also skip bank sizing and the memory test when a block
like the hook's is present and the live MEMCFG matches its copy (rewritten from the copy if the reset cleared it); a power cycle empties DRAM, so the marker proves its own freshness. One caution
from iris: a MEMCFG write before the marker check broke the stock path there, cause not diagnosed, so our build writes it only after finding the marker. The saving is not measured: no Indy PROM
trace is held.

**Origins: a cold-class reset after the flash write; the little-endian half skips the repeats.**
- IRIX to NT is a program-only write of bit 15 to zero. NT to IRIX sets it again and needs an erase of sector 0, where the reset code lives (sections 11.2.3 and 11.2.4). Our little-endian
  half runs the erase and program from RAM, in its first instructions, not the HAL (section 12.4). The erase time depends on the part, which is unknown (typical NOR sectors take 0.1 to 2 s; estimate).
- The reset, in order of preference. Origin 200 and 2000: the whole-Hub reset (`NI_PORT_RESET` `0x81`), the one the stock PROM and the HAL already store, if it reloads the CPU's mode bits (unknown,
  RE-6). If it does not, the order stays and the machine is back in the old half, so the switching routine leaves a pending-switch flag stating the order it expects. The entry sees a Config.BE that
  disagrees, prints that the reset did not re-latch and asks for a power cycle, and the L1's reset or the front-panel button (a cold reset) completes the switch. Origin 300 and 350: the Bedrock's
  local reset is soft-class in the model and unverified (software expectation), and the L1 that drives per-node reset is unread, so the only reset known to re-latch is a power cycle or the L1's
  reset. The fast path there is unknown until RE-7 and the L1 are answered.
- **What the little-endian side skips after a switch.** On the working route nothing: the ARC stage's front-end runs no full memory test, so the only full pass is the stock one after NT to IRIX, which cannot be skipped (it is SGI's code). On the final route the little-endian side is SGI's whole path built little-endian, so NT boots through the full pass, memory test included (about 218 of the 1,071 million model instructions on the IP27, 20 percent; model count, not time), unless a mark lets it skip what the old half just did. The candidates for the mark:

  | Store | Reachable | Survives | Verdict |
  |---|---|---|---|
  | The processor-interface flag the stock PROM already uses across its own Hub reset (magic `0x52737430`) | first instruction | a Hub reset (inferred from the PROM's own use); not an L1 or AC reset, which is the right expiry | **Chosen.** No flash wear, and a power cycle clears it |
  | Flash log sectors 14 and 15, append-only (program-only, no erase) | first instruction | everything, so it never expires by itself, and a DIMM swap after a power-off could meet a stale flag; whether the stock PROM keeps an unknown record there is unknown | Rejected for the skip. Acceptable only as the switch request's backup |
  | NVRAM byte `0x467` (named for choosing the PROM's order, read by nothing held) | after base I/O discovery, which on the IP27 is ahead of the full memory test | everything, so it never expires | Rejected for the skip. Usable for a one-shot request read after discovery |

  Whether DRAM contents survive a cold-class reset is unknown (refresh stops or the Hub clears it, neither shown). The mark says that the test passed moments ago, not that RAM holds data.
  Nothing in the design depends on DRAM contents.

**O2: the power cycle.** The only restart known to re-read the module's mode stream (section 11.8). The route: write the calendar alarm, power down with `cpu_powerdown`, and the wake brings the module back cold. The kernel's alarm routine sets hour and minute only,
so the wake is at the next matching minute. Set one minute ahead it comes between 0 and 60 s after the write; set while the seconds hand is past about 50 it risks a wake a day late, so the
PROM writes minute plus two in that case. The DS1685's alarm registers also carry a seconds field. If the wake logic honours it, a wake 10 s ahead would cut the wait to about 10 s plus power-up.
Whether it does is unknown, and settling it is a physical test (section 12.6). The pass after the wake is the full little-endian PROM path: RAM is gone, so nothing may be skipped. The front-panel
reset button cuts and restores power at once (owner's guide), a power cycle with no alarm wait; no software equivalent is known. The O2 is the one machine where a switch costs a minute.

**Octane: nothing.** No authentic software route changes the order (section 11.2.5): HEART's `COLD_RST` and `SW_RST` reload of a mode word is unknown, and no HEART field selects the order. The
design adds no fast path. The order is a launch-time module population, so staying on NT after a launch costs no reset and switching is a different launch. A runtime restart, the model's
`x-cpu-byte-order`, is an emulator shortcut and stays out of the design.

### 12.4 One keystroke, from either OS

Each route sets the latch and resets once. The writer is always platform firmware code or the HAL's equivalent of it, because IRIX userland cannot write the latch (the owner's ruling that the
variable is a view of the latch, section 11.6).

**From NT.** A small Win32 program, `restart-irix.exe` (placeholder), shortcut in the Start menu. It enables `SeSystemEnvironmentPrivilege`, sets `OSBOOT=irix` through
`NtSetSystemEnvironmentValue`, which reaches the HAL's `HalSetEnvironmentVariable`, then calls `NtShutdownSystem(ShutdownReboot)`, which ends in `HalReturnToFirmware`. The HAL does the
platform's part:

| Machine | `HalSetEnvironmentVariable("OSBOOT")` | `HalReturnToFirmware(Reboot)` | What the user sees |
|---|---|---|---|
| Indy | writes EEPROM word 0 (mask `0x8400`, the write path established, with a timeout) | CPUCTRL0 `WR_ST` | NT shuts down, one stock POST, IRIX |
| O2, phase 2 | sends the select command to the extended emulator over serial port 2 and waits for its reply | sets the alarm, `cpu_powerdown` | NT shuts down, the screen goes dark for up to a minute, one POST, IRIX |
| O2, phase 1 | cannot write the latch; the tool says so and tells the user to switch the module's profile | powers down on the user's go-ahead | the user switches the profile by hand |
| Origin 200, 2000, Origin 300, 350 | leaves a switch request in the processor-interface flag (a command, cleared when read, not a copy of the choice) | the whole-Hub reset, or the node's reset | NT shuts down, the first instructions of our little-endian entry read the request, erase and program the word from RAM and reset again, then the stock path (still in flash) runs as IRIX's PROM. The second reset is about a hundred instructions in, so the user sees one boot |
| Octane | refused | none | message only |

The HAL never erases flash at run time: the sector holds the reset code, and a power loss in the erase leaves the machine unbootable, which is why SGI's flasher refuses it on the local node.
NT's ordinary Restart does not set `OSBOOT`, so it returns to NT on every machine and, on the Indy, takes the `WR_ST` fast path of section 12.3, a restart with no stock pass and no stub.

**From IRIX.** A shell script around IRIX's stock `nvram` command (software expectation, administrators set PROM variables with it; not read in a held reference), and no IRIX code written here.
- Indy: set `OSLoader` to the stub's file and reboot. The stock PROM POSTs, runs the stub, which does its own flip (the stub's flip, not the stock routine, section 11.2.1), restores `OSLoader`
  through the PROM's `SetEnvironmentVariable` and restarts with `WR_ST`. Cost: one stock pass, the stub's disk read and a little-endian pass that skips POST. With the dual chip, the same request
  can be a reserved `OSLoader` value that the big-endian half's autoboot reads, a declared divergence that saves the stub's read.
- Origins: on the working route this is the chain loader itself: the stock PROM runs to the boot of the shim from a volume header (the stock pass is spent), the shim writes the boot block and the word and cold-resets, and our entry runs. A one-shot variable read by the stock PROM would not save it, because the PROM reads
  the NVRAM only after its I/O discovery. If IRIX's `flash` driver can write the mode word from userland, a script could write it and reboot, and the stock pass would be the PROM's own boot-time minimum. Not traced, so unknown.
- O2, phase 2: a small program that writes the select line to the emulator on `ttyd2` and then powers off with an alarm (no user command for the kernel's power-off and alarm is held). A plain `reboot`
  does not re-latch.
- Octane: none.

**From the PROM menus.** The big-endian half's "Start Windows NT" item and the little-endian half's "Start IRIX" item set `OSBOOT` and reset, as section 11.6 has it. This is case B of
section 12.2 and costs the pass already spent. `setenv OSBOOT nt` at the command monitor does the same.

A request is a command, consumed once. If a request and the latch ever disagree (a lost write, a reflash) the latch wins, and the entry code says which it saw.

### 12.5 Timings

Measured values are wall-clock time on the emulator, on a host that ran other jobs (load averages 130 to 450 in the O2 runs), to the Begin Logon box with the NT ARC stage at the reset vector in
place of the PROM. They show the guest-side cost of the stage and are not hardware times, and no hardware boot was timed. The design columns count what runs, not seconds, because no held log gives
the model's instruction rate against the wall clock; the counts are design-derived estimates, not measurements.

| Machine | Now: stage at reset, to Begin Logon (measured, emulator) | Staying on NT (estimate) | Switching NT to IRIX (estimate) | Switching IRIX to NT (estimate) |
|---|---|---|---|---|
| Indy | by 60 s on iris, the first screenshot of one run ([windy notebook](../notebooks/windy.md)) | restart: no stock pass (`WR_ST`, marker). Power-off: one stock pass, the stub, two `WR_ST`. Later rung: neither | the EEPROM write, `WR_ST`, one stock pass | one stock pass, the stub, its flip, `WR_ST` (the hook route as built) |
| O2 | 147.6 s median, 133.7 to 174.0 s over six runs (`o2-desktop`, QEMU; the variant with GBE at 65 MHz) | one PROM pass, 759 million model instructions to the first menu plus the 5 s Esc wait | a power cycle, up to 60 s, plus one PROM pass | the same |
| Origin 200, 2000 | not timed alone. The archived logs send Ctrl+Alt+Delete at 210 s, and the checks now wait for the screen | working route: the front-end and the layer only: no stock pass, no memory test, no Hub reset. Final route: one little-endian PROM pass, 1,071 million model instructions to the CPU PROM's last line, unless a mark skips it | the second reset, then the stock pass in full: 1,071 million model instructions to the CPU PROM's last line | the stock pass to the shim, the flash write, one cold reset, then as the left column |
| Origin 300, 350 | by 160 s on QEMU, the first frame of a series of fourteen that all show Begin Logon ([ip35 notebook](../notebooks/ip35.md)) | as the Origin 200 | as the Origin 200, 2.57 billion model instructions to the first banner line; the reset may need a power cycle until RE-7 | as the Origin 200 |
| Octane | 190 s to the desktop on QEMU ([octane notebook](../notebooks/octane.md)) | not designed | none | none |

Order of magnitude on hardware, an estimate that ignores flash, memory and device waits: one instruction per two clocks at 200 MHz (R5000, O2), 180 MHz (R10000, Origin 200) and 500 MHz (R14000,
Origin 350) gives about 8 s for the O2's 759 million, about 12 s for the Origin 200's 1,071 million and about 10 s for the Origin 350's 2.57 billion. Real machines will take longer.
What the design saves does not depend on those rates: a passes count. On the Origins' working route NT stays with no stock pass at all, and on the final route it pays one PROM pass unless the mark skips it. The Indy's final route removes its power-off pass, a switch from a running
OS costs one reset plus the other OS's single pass, and the O2 stays the slow one.

### 12.6 Decisions for the owner

1. **Skip the full memory test on the pass after a switch.** Open on every machine: the little-endian PROM runs SGI's whole path, so NT boots through the test unless a mark skips it. The big-endian side stays stock-identical and runs its full POST after NT to IRIX.
2. **A one-shot switch request.** A command the first code reads and clears (the processor-interface flag, an IRIX `nvram` variable), alongside the latch and not a second copy of it. It lets
   the HAL and IRIX ask a PROM that owns the flash write. Lean: yes. It holds no OS choice, and a disagreement resolves to the latch.
3. **Settled by D-0032 (2026-11-26).** NT to IRIX on the Origins erases the sector with the reset code, from RAM, in the little-endian PROM: the smallest erase unit, program and verify at once, a stock copy kept in flash where it fits, and a warning first. A power loss in that window still leaves a one-node machine unbootable, and a two-node Origin 2000 can recover from the other node.
4. **Physical tests that would improve the numbers,** none proposed until the owner agrees: whether the O2's DS1685 alarm honours a seconds field (cuts the switch from about a minute to about
   ten seconds), whether the Origin's whole-Hub reset re-latches (RE-6), and whether DRAM survives a Hub cold reset. Each needs the proposal the repository's rules require.
5. **IRIX side.** Whether a script around `nvram` is enough, or the IRIX route is left to the PROM menu item. We build no IRIX code.
6. **The Octane has no switch.** Accept that the order is a launch-time choice.
7. **The five-second Esc wait** on the little-endian half is SGI's behaviour and the only way into the menu for recovery. Keeping it costs 5 s per NT boot on the O2 and Indy. Lean: keep.

### 12.7 Not verified

Nothing here was run by its author. The working-route behaviour above is taken from section 1.2's table and the replan and was not checked against [chain-load](chain-load.md). Instruction counts are the model's, from
one-processor captures on the Origin 200 and two on the Origin 300, and the decision-point counts add first-run blocks, so a loop at the decision would add to them. Hardware floors are arithmetic,
not measurements. The wall-clock values come from different notebooks, hosts, loads and revisions and cannot be compared across machines. Unknown and carried over: whether a Hub reset or the
Bedrock's reset re-latches (RE-6, RE-7), whether `WR_ST` keeps MEMCFG, whether the processor-interface flag survives a whole-Hub reset (inferred from the stock PROM's own use), whether DRAM contents
survive a cold-class reset, whether the DS1685 wake honours seconds, whether IRIX userland can write the CPU flash or the MC's EEPROM, the erase time and recovery route of the Origin's flash, and
everything about the Octane's first fetch.

## Sources

[byte-order-reset-ip27-ip35](../research/byte-order-reset-ip27-ip35.md), [ip22-ip28-feasibility](../research/ip22-ip28-feasibility.md),
[spike-indy-endian-iris](../research/spike-indy-endian-iris.md), [o2-feasibility](../research/o2-feasibility.md),
[octane-feasibility](../research/octane-feasibility.md), [octane-memory-escape](../research/octane-memory-escape.md),
[arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md), [prom-knowledge-inventory](../research/prom-knowledge-inventory.md),
[prom-rust-pipeline](prom-rust-pipeline.md), [o2-little-endian](o2-little-endian.md),
[indy-firmware-handoff](indy-firmware-handoff.md), [origint-nt-platform](origint-nt-platform.md),
[ip35-nt-platform](ip35-nt-platform.md), [octane-nt-platform](octane-nt-platform.md), the [prom notebook](../notebooks/prom.md),
the [devarc README](../../devarc/README.md), and chips `software/firmware/byte-order.md`, `devices/mc`,
`platforms/ip27/node-configuration.md`, `platforms/ip27/power-and-reset-domains.md`, `platforms/ip35/boot-flash.md`,
`devices/heart`, and for section 11 `platforms/ip22/dual-boot.md`, `platforms/ip27/dual-boot.md`, `platforms/ip35/dual-boot.md`,
[o2-mode-bits-sdz-mods](../research/o2-mode-bits-sdz-mods.md), `platforms/ip32/reset-byte-order.md` and `platforms/ip30/reset-byte-order.md`, and for section 11.8 `devices/crime`, `devices/mace`, `platforms/ip32/cpu-module-connector.md` and `platforms/ip32/rear-serial-ports.md` (both at `d87503c6`), and the sdz-mods tree under `prom/sdz-mods/` in the Library. No IRIX source, restricted store, leaked Windows source or WRK was opened.

