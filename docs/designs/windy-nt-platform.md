# Windy: the NT 4.0 platform layer for the SGI Indy (IP24) and R4x00 Indigo2 (IP22)

Status, from the [Indy notebook](../notebooks/windy.md) and [status page](../status/ip22-indy.md) as of 2026-11-29. Every result is from iris; nothing has run on hardware.

- The Indy boots through SGI's stock PROM plus the hook to a logged-in NT desktop (`indy-prom-desktop`, passed 2026-11-29 on iris `indy/nt` `2311cb13d`; banner `Windy HAL (IP24 Indy)`, R4400SC, clock 75,008,700 Hz). An earlier route with devarc absent reached the desktop in 10 of 10 boots, and a restart returned to logon (notebook, 2026-11-24).
- Setup from the CD runs unattended (`indy-setup`, three runs on 2026-11-28): `setupldr` from an iris CD at SCSI id 4, text mode with the OEM HAL and miniport, GUI mode, two restarts, the installed desktop. The old text-mode loop was iris's BadVAddr for unaligned loads, fixed in that branch ([shared notebook](../notebooks/shared.md), Setup fixes, 2026-11-26).
- The Indigo2 reaches the desktop on iris through its own stock PROM (`indigo2-prom-desktop`, `indigo2-desktop`, 2026-11-27).
- Every Indy check needs iris branch `indy/nt`, which is not on iris's upstream `main`.

Revised after an [independent review](../research/review-windy-nt-platform.md).

Windy is the IP22/IP24 counterpart of the [windo2 design](windo2-nt-platform.md) and reuses its toolchain, loops and patched-CD install (windo2 sections 1.2 and 5.2 to 5.6). It lives in the shoji repository; emulation on iris comes first. Names are placeholders until the owner names them.

**Boot route** (the [plan's](../plan.md); [authentic-firmware, section 1.2](authentic-firmware.md#12-the-near-term-rung-chain-loading-from-the-stock-prom); built): SGI's stock PROM on a modified chip carrying a reset-path word and a 24-word hook (a socketed-part swap, allowed by the project's hardware-change rule as amended 2026-11-25; iris loads the chip image as its PROM). A big-endian stub on the volume-header disk moves a RAM bank to physical 0 and calls the PROM's own flip routine, which writes the EEROM and `WR_ST` to restart the CPU little-endian. The hook then hands control to a little-endian layer, the Indy half of the development-only ARC loader (shoji branch `devarc`, never shipped). [chain-load](chain-load.md) generalises this; there is no devarc-at-reset form of the Indy. A rebuilt PROM (later) replaces the chip image and the hook ([authentic-firmware, section 3.1](authentic-firmware.md#31-indy-and-indigo2)). The product firmware is a separate effort.

**Ratings** are the six of QEMU's SGI manual pages (`docs/devel/sgi-manual-pages.rst` in the QEMU repository): **established** (a published specification states it), **observed** (a shipped binary, capture or run shows it), **software expectation** (a public driver or the shipped PROM assumes it), **inferred**, **approximation** (a stated model choice) and **unknown**. Choices carry no rating. Sources: "MC", "HPC3", "IOC", "REX3" are the Indy chip specifications in the Library (`graphics/indy/erikarn-sgi_indy_*.pdf`); "DS1386", "WD33C93A", "Z85C30" the datasheets in `datasheets/sgi/indy/`; "Linux" the public `arch/mips/sgi-ip22` and driver sources; "PROM page" chips `platforms/ip22/prom-software.md` at `07d75a13`; "iris" the emulator at `d4fea4a20` plus spike branches `spike/indy-le-endian` and `spike/indy-nt-path`. Every iris result is a model result.

## 1. Scope and shape

| Piece | Role | Stock, adapted or new |
|---|---|---|
| HAL (`hal.dll`) | 69 exports; one image for both boards, chosen at run time | new |
| WD33C93A ScsiPort miniport | disk and CD over HPC3 SCSI DMA ([5.1](#51-scsi)) | new |
| Newport miniport | under stock `videoprt.sys` and `framebuf.dll` ([5.5](#55-display)) | new |
| Keyboard and mouse | stock `i8042prt` with two Port ranges ([5.3](#53-keyboard-and-mouse)) | adapted |
| Seeq NDIS miniport, Z85C30 serial driver | built after the desktop; `indy-net`, `indigo2-net` and `indy-serial`, `indigo2-serial` passed ([5.2](#52-ethernet), [5.4](#54-serial)) | new |
| BE stub, Indy layer of `devarc` | boot chain ([7](#7-firmware)), development only | new |

The install-image builder is windo2's plus an Indy machine entry and a volume-header disk step. The build is windo2's too: Rust, `no_std`, rustc to Microsoft MIPS COFF, `LINK32.EXE` 2.42 under Wine, `.pdata` post-link tool. Target little-endian **MIPS III**, 32-bit pointers, soft float; one `global_asm!` module holds cache operations, `ld`/`sd`, TLB writes and interrupt stubs. The stub is a second, big-endian target in the same container.

Order: **IP24 with an R4400** (iris models it), then R5000, then IP22; R4600 and the board-level secondary cache last. Out of scope at first: R8000 and R10000 boards, GR2 and IMPACT graphics, audio, VINO, parallel port, EISA, RAM above 256 MiB.

## 2. The machine as NT sees it

| Physical | What | Notes |
|---|---|---|
| `0`..`0x7ffff` | 512 KiB alias of RAM | exception vectors; established (MC section 4). Eclipsed by a bank at base 0: unknown |
| `0x80000`..`0x9ffff` | Indigo2 only: EISA I/O (`0x80000`) and its alias (`0x90000`); EISA memory `0xa0000`..`0x07ffffff` | established (MC); deferred |
| `0x08000000`..`0x17ffffff` | low RAM, banks 0 and 1, 256 MiB | established; KSEG0 `0x88000000` |
| `0x1f000000`, `0x1f400000`, `0x1f600000` | GIO slots: graphics, EXP0, EXP1; REX3 registers at `+0xf0000` | established (MC, REX3) |
| `0x1fa00000` | MC | established |
| `0x1fb80000` | HPC3: SCSI and Ethernet DMA `+0x10000`, general `+0x30000`, WD33C93A 0 and 1 `+0x44000`, `+0x48000`, Seeq `+0x54000`, RTC and battery RAM `+0x60000` | established (HPC3 section 3) |
| `0x1fbd9800` | IOC: parallel `+0`, SCC `+0x30`..`0x3c`, keyboard `+0x40`, `+0x44`, INT3 `+0x80`..`0xac`, 8254 `+0xb0`..`0xbc`. Indigo2 INT2 at `0x1fbd9000` | established (IOC); INT2 address: software expectation (Linux, iris) |
| `0x1fc00000` | boot PROM | established |
| `0x20000000`+ | high RAM | not in KSEG0; out of scope |

Every device is below 512 MiB, so the HAL uses KSEG1 with no TLB entries. NT needs RAM at page 0 and a free block at 6 MiB ([requirements](../research/nt4-mips-requirements.md) section 2); the stock map has neither. iris accepts a bank at base 0 (observed, model behaviour); whether the MC does is **unknown** (risk 1).

## 3. Byte order and `ip22hw`

NT drivers touch registers with plain loads and stores and no HAL hook can swap them (observed: DDK `READ_REGISTER_*`), so the HAL, the miniports and the devarc layer reach hardware only through `ip22hw` ([6](#6-shared-crates)).

**The Indy differs from the O2.** The [little-endian O2 design](o2-little-endian.md) swaps wide registers because CRIME and MACE document no little-endian operation. The Indy chips were designed for either order: the CPU's endian bit travels with each GIO64 cycle and the chips follow it (established: HPC3 1.4, 2.1, 2.3.1; MC 1.3 and 5; REX3 4.1). Nothing below swaps.

- **Word registers are value-preserving:** HPC3 and REX3 registers and DMA descriptors ("word oriented code will not be endian sensitive", established, HPC3). REX3 registers are 64-bit pairs with the most significant word at the lower address (`HOSTRW0` `0x230`, `HOSTRW1` `0x234`; REX3 4.1), so **no doubleword stores to REX3**.
- **Every 8-bit register is a byte access, never a word access:** all of the IOC (INT3, 8254, SCC, 8042, panel, system ID, reset), the WD33C93A, Seeq, RTC and battery RAM. External devices sit in bits 7:0 and **reads replicate the byte across the word** ("four copies of the same 8 bits", established, HPC3 2.1), so `read32` of INT3 local status returns `0x0b0b0b0b`, not `0x0b`, and a demultiplexer that ANDs it with a mask would find bit 31.
- **The lane is inferred.** A little-endian byte access at word offset `+0` reaches bits 7:0 (**inferred, strongly**): the HPC3 sub-word lanes are the big-endian ones with the address exclusive-ored by 3 for a byte and 2 for a halfword (inferred; chips `cfd642ee`, `devices/hpc3/byte-order.md`). The specs establish that devices are in bits 7:0, that word access is endian-neutral and that byte and halfword code is endian-sensitive, but not which byte address maps to bits 7:0. MC 1.3's byte-address figure shows little-endian byte 0 at bits 7:0. Risk 3.
- **Main memory is doubleword-invariant, unlike the devices** (established at specification level only, from the MUX, MC, GIO64 and R4000 texts, not observed on hardware; chips `cfd642ee`, `platforms/ip22/reset-byte-order.md` 7.2). The bits a big-endian access reaches at `a` are reached by a little-endian byte at `a ^ 7`, halfword at `a ^ 6`, word at `a ^ 4` and doubleword at `a`. It matters only where big-endian code writes what little-endian code reads (the stub's staged images and the hand-off block).
- **MC registers answer at two word addresses**; a little-endian CPU uses the even one (`+0`, `+8`) (established, MC section 5).
- **DMA is steered by software-set bits**: a per-channel endian bit (SCSI control bit 1, Ethernet control bit 8, PBUS control bit 1) and a descriptor bit (GIO_MISC bit 1). Set little-endian, no driver swaps payload or descriptor bytes (established: HPC3 1.4, 2.1, 2.3.1).

| Access | `ip22hw` primitive | Rule |
|---|---|---|
| MC register | `mc32(off)` | `lw`/`sw` at `off & !4`, value as is |
| HPC3, REX3 word register | `read32`, `write32` | `lw`/`sw`, value as is; REX3 word stores only |
| every 8-bit register (IOC incl. INT3, WD33C93A, Seeq, RTC, battery RAM) | `dev8(addr)` | `lbu`/`sb` at word offset `+0` |
| DMA descriptor | plain `u32` fields | HPC3 descriptor endian = 1 |
| Packet and sector bytes | plain bytes | channel endian = 1 |
| File the stub stages for the layer (big-endian code, memory) | `ip22hw::lanes::le_image_pair` | per doubleword, swap the two words and the bytes of each |
| Hand-off block the stub writes for the hook (big-endian code, memory) | `ip22hw::lanes::le_word_slot` | word *i* is stored in slot *i* ^ 1 |

iris's first lane mirror (byte `a^3`, halfword `a^2`, doubleword halves swapped, words unchanged) was word-invariant: right for devices, wrong for memory. iris's `indy/nt` branch (2311cb13d, not on iris `main`) now makes memory doubleword-invariant (1996021a0) and keeps devices at `a^3` through the MC's steering (1724e4b08). It also hides the 8-bit rule: its IOC `read32` zero-extends the byte ([8](#8-what-iris-needs)).

Ordering: HPC3 has a one-stage write queue and stalls a read of the same external device until its write completes (established, HPC3 2.3.1.1), so a control write that must land is followed by a read of the same device, and a store before a DMA start by `sync` and such a read.

## 4. The HAL

[windo2 section 3](windo2-nt-platform.md#3-the-hal) applies except for CRIME, MACE and GBE. Below are the IP22/IP24 values.

### 4.1 Initialisation

The layer guarantees the entry state ([7.3](#73-the-indy-layer-of-devarc)): little-endian, Status `0x20000000`, interrupts off, Config.K0 = 3, primary caches and TLB initialised, INT3 sources masked, HPC3 DMA stopped. Phase 0 adds:

1. Board: IOC system ID (`0x1fbd9858`, byte read) bit 0 is 0 for the Indy's IOC (Guinness), 1 for Full House (Indigo2) (established: IOC). Select INT2 or INT3 addresses and the NVRAM writer; log the MC system ID revision.
2. PRId and Config pick the cache class ([4.4](#44-caches)). `KeNumberTbEntries` = 48 (R4000, R4400, R5000: established; R4600 inferred), `KeNumberProcessIds` = 256.
3. Bus-error routines decoding the MC CPU and GIO error registers (`0x1fa000e0`..`0x1fa000f8`); a cache-error routine that bug-checks; a probe flag so an access to an absent chip is skipped.
4. Quiesce 8254 counters 0 and 1 and clear both timer interrupts ([4.2](#42-interrupts)).
5. Calibrate Count ([4.3](#43-clock)), fill `HalDispatchTable`, `KeSetTimeIncrement(100000, 10000)`, print the banner (board, MC and IOC revisions, CPU part, Count rate).

### 4.2 Interrupts

INT2/INT3 collect sources into five CPU levels (established, IOC 2.5) and pass them to the MC, which writes the CPU's Cause bits when a line changes (established: MC 2.8). CPUCTRL0 bit 13 (`INT_EN`) must stay set, so the HAL only read-modify-writes CPUCTRL0. The line assignment is a software expectation (Linux `ip22-int.c`); the IRQL map is windo2's (it must not decrease with the line).

IP0 and IP1 are the kernel's (IRQL 1 APC, 2 DPC). IP2 is INT3 level 0, local 0 (SCSI, Ethernet, serial, keyboard, mappable 0; IRQL 3). IP3 is level 1, local 1 (panel, HPC DMA, AC fail, retrace, mappable 1; IRQL 4). IP4 and IP5 are the 8254 timers (levels 2, 3; IRQL 5), quiesced behind a spurious handler. IP6 is level 4, bus error (MC, HPC, EISA status; IRQL 6). IP7 is Count/Compare, the system clock (IRQL 7); level 8 (profile) is unused.

`IrqlTable` is `ff fe fc f8 f0 c0 80 00 00`. Two demultiplexers serve IP2 and IP3: read local status **by byte**, AND with the HAL's mask shadow, serve the highest set bit; local 0 bit 7 leads to the mappable status and mask 0. Linux notes an INT2 defect, a FIFO-full interrupt that fires without latching its status bit, so an empty local 0 dispatch counts as bit 0 (software expectation).

Vectors: `0x20 + bit` local 0, `0x28 + bit` local 1, `0x30 + bit` mappable status, `0x40 + n` EISA IRQ *n*. A node's ARC (level, vector) pair selects one (level 0, 1, 2 for local 0, local 1, mappable; vector is the bit), and `HalGetInterruptVector(Internal, ...)` returns vector and IRQL.

| Source | Group, bit | Vector | IRQL | Used |
|---|---|---|---|---|
| WD33C93A 0, 1 | local 0, 1 and 2 | `0x21`, `0x22` | 3 | yes; channel 1 on Indigo2 only |
| Seeq Ethernet | local 0, 3 | `0x23` | 3 | yes (`seeq8003.sys`) |
| mappable 0 summary | local 0, 7 | none | 3 | on when any mapped source is |
| panel, AC fail | local 1, 1 and 5 | `0x29`, `0x2d` | 4 | logged |
| EISA | map, 3 | `0x33` | 3 | Indigo2, deferred |
| Keyboard and mouse | map, 4 | `0x34` | 3 | yes, one line for both |
| Serial, both channels | map, 5 | `0x35` | 3 | later |
| 8254 timers, bus error, Count/Compare | IP4, IP5; IP6; IP7 | none | 5; 6; 7 | quiesced; decode and bug-check; clock |

All other sources (GIO FIFO full, MC DMA, parallel, GP0 and GP2, HPC DMA, VINO, Newport retrace, GIO expansion) stay masked. The bits are established (IOC 4.5; Linux agrees). `HalEnableSystemInterrupt` sets the local mask bit, or mappable mask 0 plus local 0 bit 7. Mappable polarity stays at reset (active low).

Inputs are level and unlatched except the timers, so each device is cleared at the device, and **clearing differs by device**. An HPC3 SCSI channel clears when its control register is read (HPC3 3.3). Ethernet channels clear when software writes `clrint` (bit 1 of the Ethernet reset register, `0x1fb95014`); only `rbo` clears by reading the control register (HPC3 3.2). Unknown: how Indigo2 INT2 differs beyond its address; the `InterruptRoutine` entry convention (settled at milestone 4). iris reports the 8254 timers as map-status bits 0 and 1, which the IOC does not (map-status 3:0 are mappable inputs), so write no mappable 0/1 demultiplexer against it.

### 4.3 Clock

The system clock is Count/Compare on IP7, 10 ms, as windo2 3.5. Linux ticks this way on IP22 and IP24 including R5000 modules (software expectation) and says the 8254 "does not work because of bug", so the 8254 is no interrupt source. Count runs at half the CPU clock (software expectation). Calibration follows Linux: 8254 counter 2, fed 1 MHz by a divide-by-20 stage (established, IOC 2.4), for 20 ms, Count read at both ends, median of three, cross-checked against the MC RPSS counter (`0x1fa01000`, 100 ns, established). `KeQueryPerformanceCounter` accumulates Count wraps in the clock ISR, since Count wraps within tens of seconds.

### 4.4 Caches

All maintenance is the HAL's. Class A is R4000PC and R4400PC: I and D direct-mapped, 8 or 16 KiB, 16 or 32 byte lines (Config IC, DC, IB, DB; established), no secondary cache. Later: class B (R4000SC, R4400SC) and class C (R4600, R5000; the board-level cache is wiped, disabled and never enabled, as windo2 does for the O2; protocol from Linux `sc-ip22.c`, software expectation). R4600 cache errata are unread (unknown), which keeps R4600 last.

Class A: `HalSweepDcache` and `HalSweepIcache` make one index writeback-invalidate pass over the **total** primary size from the PCR. Page routines and `HalZeroPage` use hit operations through a temporary, colour-matched TLB entry (windo2 3.6). `HalFlushIoBuffers` does **writeback-invalidate in both directions**, because a partial line shared with unrelated data would be lost under invalidate alone. `HalAllocateCommonBuffer` returns physically contiguous memory through its uncached KSEG1 alias, where the HPC3 descriptor rings live.

DMA is not coherent: the MC snoops only graphics DMA (established, MC 3.1.3 and 5.1). iris (`spike/indy-ps2-tab`) keeps line data in its caches, so a stale line shows up there too, but only as a timing-dependent failure; the defence is windo2's per-call recording-backend host test. ScsiPort flushes a request's buffer once, before it starts, so `wd33c93.sys` bounces a read whose buffer shares a secondary-cache line with other data.

### 4.5 DMA

HPC3 DMA addresses are physical (established, HPC3 2.2) and the MC decodes them with the CPU's map, so the bus address is the physical address (inferred; whether the alias and EISA ranges decode differently for DMA with RAM at base 0: unknown). A descriptor is three words (buffer, count and flags, next), quadword aligned, and neither it nor a buffer crosses a page (established), so one descriptor per physical run split at 4 KiB. `HalGetAdapter` behaves as windo2 3.7 for a 32-bit scatter/gather master, `IoMapTransfer` returning the physical run unchanged (inferred; settled at milestone 5).

### 4.6 GIO and address translation

NT has no GIO interface type. Every on-board chip and the Newport slot are `Internal`: physical = bus address, I/O space reported as memory (MIPS has no port space, so `READ_PORT_UCHAR` is a plain load), drivers map with `MmMapIoSpace`. GIO option cards are not enumerated, and `HalGetBusData(PCI)` returns 0. EISA (Indigo2) has no address translation: only the shipped kernel's own reads exist, so `HalGetBusData(EisaConfiguration)` answers slots 1 to 4 with a slot record holding the four-byte product ID (0xff x4 is the empty-slot code 0x83; function count 0, because nothing reads function records) after a no-fault probe of the interface unit at `0x9ffc0`, and `HalTranslateBusAddress` still refuses EISA. A big-endian CPU's byte accesses use the port address as written (established, chips `platforms/ip22/eisa-slots.md`); the little-endian lane (`port ^ 3`, `ioc2::eisa::port_addr`) is inferred, and 16- and 32-bit lanes and EISA memory are unknown, so only byte accesses are offered. The bell uses the same lane rule.

### 4.7 Display for boot text

`HalDisplayString` depends on no driver. The stock PROM initialises Newport for `console=g`; the display node carries mode and register base ([5.6](#56-the-configuration-tree)). The HAL draws with REX3 as Linux's console does (software expectation): block draw for the background, then per glyph row a stipple write (`zpattern`, the row in the top byte) over an 8x16 cell, colours 0 to 15 through `colori`. All REX3 stores are words. The font arrives through the loader block as windo2 3.9; console and font parser are shared with the other HALs ([boot display design](hal-boot-display.md)). Whether the Indy 8-bit board variant needs different DCB writes: unknown.

### 4.8 Restart, RTC and NVRAM

| `HalReturnToFirmware` | Action |
|---|---|
| Restart, Reboot | IRIX calls ARCS Reboot (established, chips `platforms/ip22/restart-halt-and-power-off.md`), so the HAL first calls the little-endian layer's Reboot entry when the SPB at `0x80001000` is ours (SGI's big-endian entry is never called from this CPU). The entry, or the HAL when there is none: flush caches, read-modify-write CPUCTRL0 **`WR_ST`** (bit 16): restarts the CPU, re-reads the CPU-config EEPROM, and refresh continues so RAM stays. The spec says it resets "most of MC", so whether `MEMCFG` survives is **unknown** (MC 5.1); iris keeps it, and the hook relies on that (writing `MEMCFG` from the hook broke the stock path in iris, [hand-off](indy-firmware-handoff.md#divergences)). The hook finds the layer's marker in a FirmwarePermanent page (not physical `0x400`, which NT overwrites and the stock PROM uses) and re-enters the layer |
| Return to PROM | CPUCTRL0 **`SIN`** (bit 9), "same effect as cycling power" (MC 5.1; the PROM re-sizes memory, so `MEMCFG` is not a question; Linux restarts this way: software expectation). The stock PROM then boots normally |
| Halt | IRIX calls ARCS Restart, whose PROM routine shows "Okay to power off the system now. Press any key to restart." and (inferred) waits for a key. The HAL calls the layer's Restart entry, which does the same; without it, the old text and power-off |
| Power down | IRIX's `cpu_powerdown` (established): mask the DS1286 watchdog alarm, zero the watchdog, then repeat the front-panel store and clear a time-of-day alarm. `prompoweroff`, which sends an Indy through ARCS PowerDown first, is not read |

**RTC.** One driver for the Dallas DS1386 (Indy; iris) and DS1286 (Indigo2; Linux uses one `ds1286` driver for both): same 14-register map (software expectation), BCD, byte access; command bit 7 freezes the external copies for a consistent read (DS1386). The year has two digits and is written as `year - 1940`; the HAL reads it the way IRIX does (a byte below 45 counts from 1970, else from 1940) and refuses to write a year outside 1985 to 2039 (chips `devices/ds1286`, established from IRIX 6.5.22 and the PROM).

**Boot variables.** The PROM's 256-byte settings block lives in DS1386 battery RAM (Indy) or a 93C56 EEPROM (Indigo2) (observed in iris `sgi_nvram.rs`). The Indy's `OSLoader` field is 18 bytes, `OSLoadFilename` 28, `OSLoadOptions` 12 ([arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md) 6.3): too small for NT paths, and the same fields boot our stub. **Decision: NT's variables never go in the PROM's block.** `HalSetEnvironmentVariable` writes a small block in a FirmwarePermanent page, which the layer reads after a `WR_ST` restart; the builder seeds the default from a file on the volume-header disk, so a power cycle returns to it. The layout and code are the NT ARC stage's (`arcfw::env`), shared with the HAL (`ip22/hal/src/bootvars.rs`; the page address comes from the platform data). Setup's one `SetEnvironmentVariable` for `SystemPartition` (arcs-vs-nt-arc 6.3) would be lost at a power cycle, so the builder pre-seeds the final layout. The PROM block and the station address (`eaddr`, offset 250) are read, never written.

## 5. Drivers

Each driver uses `ip22hw` and `nt-bindings` ([6](#6-shared-crates)) and takes its resources from the configuration tree ([5.6](#56-the-configuration-tree)).

### 5.1 SCSI

No stock driver fits (the media's `[SCSI]` list has no WD33C93 or HPC3 entry), so: **a ScsiPort miniport**, one instance per channel.

**Registers.** The WD33C93A shows two registers, address/status and data/command, at HPC3 `+0x44000` and `+0x44004` (channel 1 `+0x48000`, the address the stock PROM and IRIX use for it; iris decodes it nowhere else); the rest is indirect through the address register (established: HPC3 map, WD33C93A 6.2; Linux uses byte `+3` and `+7`, here `+0` and `+4`). Chip clock 20 MHz (software expectation: Linux). Burst DMA is DMA-mode select `001` in Control register bits 7:5, value `0x20` (established: WD33C93A 6.2.4).

**DMA.** HPC3 SCSI channel 0 at `+0x10000` (channel 1 `+0x12000`): next-descriptor pointer, control, DMA and PIO configuration. Control bits: 0 interrupt latch, 1 endian, 2 direction, 3 flush, 4 `ch_active`, 5 `ch_active_mask`, 6 `ch_reset`, 7 parity error. Two rules bind the start sequence (established, HPC3 3.3): `ch_reset` is set at power-on and **must be 0 before `ch_active` can become active**; `ch_active` takes the written value only when `ch_active_mask` is 0 (the mask is write-only).

- **Start:** write endian, direction, `ch_reset` 0 and `ch_active_mask` 1; write the descriptor pointer; `sync` and read the control register; write `ch_active` with the mask clear.
- **Read:** set flush with the mask set and wait for active to clear. HPC3 clears `ch_active` itself at the end of the chain (established, HPC3 2.5.2), and a flush write that set it again would restart a finished channel (inferred).
- Always append a zero-length EOX descriptor, or HPC3 refuses the last byte of a receive chain (established: HPC3 2.5.2 erratum). Pad descriptors to 16 bytes (software expectation, Linux).

**Contract.** `HwFindAdapter` sets `AdapterInterfaceType = Internal`, access ranges for the chip and the HPC3 channel, `BusInterruptLevel` 0 and `BusInterruptVector` 1 (channel 1: 2), `Master`, `NeedPhysicalAddresses`, `ScatterGather`, `Dma32BitAddresses`, the initiator ID from the platform data, and the descriptor pool from `ScsiPortGetUncachedExtension`. Channel 1 is probed with the bus-error probe flag (Linux registers it on the Indigo2 only). The ISR reads the chip status, then the HPC3 control register, which clears the HPC3 interrupt and parity latch (established, HPC3 3.3). HPC3's own SCSI interrupt sources are descriptor `XIE` and parity (HPC3 2.5.3), and it has no SCSI chip interrupt input; the chip's interrupt reaching INT3 local 0 bit 1 is board wiring (software expectation, Linux). The miniport does not use `XIE`.

The same register logic first runs as the layer's polled reader ([7.3](#73-the-indy-layer-of-devarc)). At first: asynchronous transfers, no disconnect, no tagged queueing.

### 5.2 Ethernet

Built after the desktop: `seeq8003.sys` (`drivers/seeq8003`), an **NDIS 3.0 miniport** (the characteristics NT 4.0 takes), bus master on `NdisInterfaceInternal`. `indy-net` and `indigo2-net` passed 2026-12-11. HPC3 receive and transmit channels at `+0x14000` and `+0x16000`, Seeq at `+0x54000` (one byte per word, so `dev8`), station address through a register-bank select in the transmit command register (established, HPC3 2.4; software expectation, Linux `sgiseeq`). Receive is a ring of descriptors, one per packet; HPC3 writes back the residual count, so `length = buffer - residual - 3`. The interrupt is local 0 bit 3, vector `0x23`, **cleared by writing `clrint`** (Ethernet reset register `+0x15014`, bit 1); only `rbo` clears by reading the receive control register (HPC3 3.2). The station address is PROM block offset 250 (Indy: battery RAM byte *n* at `0x1fbe0000 + 4*(64+250+n)`), passed in the network node. The register layer is `crates/seeq8003`; the 80C03 details no source settles are listed in the gap list ([IP22-06](../status/gaps/ip22.md)).

### 5.3 Keyboard and mouse

The IOC has an 8042-compatible controller (established, IOC 2.3): data at `0x1fbd9840`, command and status at `0x1fbd9844`, one interrupt (mappable bit 4) for both devices.

**Stock `i8042prt` works with two Port descriptors (observed in the shipped binary).** `I8xKeyboardPeripheralCallout` (`I8042PRT.SYS` from `NTWKS40A.iso`, RVA `0x5d10`) copies each type-1 (Port) descriptor into its port list. With **one** descriptor it sets the length to 1 and puts the command register at **base + 1** (the Jazz layout, which is why the magnum trace's single `0x80005000` range works). With **two** it sorts them ascending: lower is data, higher is command. Accessors are byte loads and stores at `+0` of each mapped port, mapped through `HalTranslateBusAddress` and `MmMapIoSpace` (Flags bit 0 set selects I/O port instead of memory). So `pckbd` and `pcms` carry two length-1, Flags 0 (memory) Port descriptors at `0x1fbd9840` and `0x1fbd9844`. A single range of length 8 would put the command register at `0x1fbd9841`, which on a little-endian CPU is bits 15:8, not the 8042.

Both nodes carry an Interrupt resource (level 2, vector 4). The callout forces the descriptor's share disposition to exclusive on non-MCA buses, then passes the raw byte as `IoConnectInterrupt`'s `ShareVector`, so any non-zero value shares whatever the tree says. Two ISRs on one vector then rely on chained dispatch and on each declining the other device's byte (the keyboard ISR tests status `& 0x21 == 1`): plausible, untested (inferred); milestone 6 asserts it with a mouse byte. The tree's Peripheral children are named `SGI-IOC2-KEYB` and `SGI-IOC2-PS2` (the Indy PROM's own names are unread: unknown; stock `i8042prt` attaches a mouse only to a pointer identifier that contains "PS2", read from the CD's driver), and `ip22/setup`'s manifest adds those two identifiers to the CD's `[Map.Keyboard]` and `[Map.Mouse]`, pointing at Microsoft's own `i8042prt` entries, so the stock driver loads without a stand-in or a renamed file. **Fallback** if the shared interrupt fails: a port driver exposing the `kbdclass` and `mouclass` internal IOCTLs as windo2 4.2, with new `[Map.*]` lines.

### 5.4 Serial

Built; `indy-serial` and `indigo2-serial` passed 2026-12-12 on a Setup-made disk: `crates/z85c30` (the register code, host-tested against a simulated chip) and `sccser.sys` (`drivers/sccser`), its own service beside stock `Serial`, which drives 16550s. Stock `Serial` stopped the Indy's first boot (STOP 0x1E) because a node's baud clock of 3.672 MHz is not one it lists, so the node carries no device data block; it also probes a listed port as a 16550 and wrecks channel B, so the HAL reports both ranges and the debugger's port on both boards (iris, 2026-12-11). The Z85C30 is not 16550-compatible. Two channels at `0x1fbd9830` (B, the PROM console and the HAL's debug port) and `0x1fbd9838` (A): command at `+0`, data at `+4`, each an 8-byte window (established, IOC 4.1), accessed by byte. The baud rate generator time constant at x16 is `(clock + 16 * baud) / (32 * baud) - 2`, with a 3.672 MHz input (software expectation: the Indigo's PROM, IRIX and Linux's `ip22zilog` all use it). The input arrives on RTxC (inferred: every shipped bring-up writes WR11 `50` and WR14 `1`, leaving the generator-source bit clear), so the driver leaves WR14 bit 1 clear and does not read the IOC's clock-select register; a rate the generator cannot make within 3% is refused, so 115200 does not work. One INT3 mappable bit serves both channels: mappable-0 bit 5 (status `+0x13`, mask `+0x17`), behind local 0 bit 7 (`+0x3`, mask `+0x7`), on IP2; IRIX uses vector 21 and no write-register-2 vector (chips `devices/int2`, software expectation). The PROM's bring-up writes (Indigo PROM: WR9 `c0`, WR4 `44`, WR3 `c0`, WR5 `60`, WR11 `50`, WR12 `0a`, WR13 `0`, WR14 `1`, WR3 `c1`, WR5 `68`; the IP22 5.3 sequence differs only in WR5 `e2`/`ea`) are the driver's reference. `KdPort*` and the console mirror use channel B polled. The tree lists one `scc` node per channel on both boards: the Indigo2's INT2, at `0x1fbd9000`, shares the Indy's register layout and wires the SCC to the same mappable bit and local bit (chips `devices/int2`, software expectation).

### 5.5 Display

**Stock `framebuf.dll`, new miniport**, as windo2 4.3. Newport has no host-addressable linear frame buffer; pixels go in through REX3 commands (established, REX3; software expectation, Linux). So the miniport presents a **shadow buffer** and a refresher pushes dirty bands.

- **Mode.** The stock PROM leaves 1280x1024, 8-bit colour index, colours 0 to 15 loaded; the first miniport reports that mode and loads a 256-entry palette. Other modes need VC2 timing tables (unknown); the 24-bit board's RGB mode follows.
- **Shadow.** The firmware reserves 1.25 MiB contiguous, FirmwarePermanent, named in the display node; `videoprt` maps it uncached as in windo2. The base is 1 MiB aligned and the 2 MiB pair behind it is reserved: `MmMapVideoDisplay` maps a video range over 64 KiB with 1 MiB TLB pages and rounds the physical base down to one (observed: an unaligned shadow was drawn 0xC0000 bytes early). The layer puts it at the top of the first 256 MiB.
- **Push.** Per dirty band of 16 lines (compared with a pool copy): block draw with host data, `xystarti` and `xyendi`, then one pixel per `hostrw0` word write in the top byte (`px << 24`), as Linux's logo path does (software expectation); `RWPACKED` is the first optimisation. A full frame is over a million FIFO writes unpacked; the cost is unknown and measured at milestone 6. The MC's virtual DMA engine is the fast path if needed (unstudied).

The driver polls REX3 busy; FIFO-full and retrace interrupts stay masked.

### 5.6 The configuration tree

Shared with the firmware. Types are ARC numbers ([arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md) 4.1); the stock PROM renumbers classes and types, while the layer and the product firmware emit ARC numbers and keep SGI's strings. The Indy PROM's strings are not recorded anywhere reached: the first work item captures `hinv -t -v` from the stock IP24 and IP22 PROMs on iris into a durable note.

| Node | Class, type | Identifier | Configuration data | Matched by |
|---|---|---|---|---|
| System | System, ARC | `SGI-IP22` (Indigo2: established; Indy: unknown) | platform data below | `[Map.Computer]` exact |
| Primary I and D cache | Cache 3, 4 | none | key: size and line | the loader (missing fails the boot) |
| SCSI adapter, per channel | Adapter, ScsiAdapter | `WD33C93` | Memory `0x1fbc4000` (ch. 1 `0x1fbcc000`) length `0x400`; Memory `0x1fb90000` (`0x1fb92000`) length `0x2000`; Interrupt 0/1 (0/2); initiator ID, chip MHz | `[Map.SCSI] wdhpc3 = *WD33C93` |
| CD | CDROM controller, FloppyDisk peripheral | PROM's | none | `scsi(0)cdrom(n)fdisk(0)` |
| Network | Controller, NetworkController | `SEEQ8003` | Memory `0x1fbd4000` length `0x100`; Memory `0x1fb94000` length `0x4000`; Interrupt 0/3; 6-byte station address, only when the settings block was valid | the NDIS binding (`seeq8003.sys` reads the registry's `NetworkAddress` first, then this block) |
| Keyboard, pointer | KeyboardController `pckbd`, PointerController `pcms`; peripherals `SGI-IOC2-KEYB`, `SGI-IOC2-PS2` | as shown | **two** Port descriptors `0x1fbd9840` and `0x1fbd9844`, length 1 each, Flags 0 (memory), data the lower; Interrupt 2/4 on both | `[Map.Keyboard]`, `[Map.Mouse]` lines the manifest adds |
| Serial, one node per channel | Controller, SerialController | `scc` (ours) | Port `0x1fbd9830` (B) or `0x1fbd9838` (A), length 8; Interrupt 2/5; no device data (stock `Serial` faults on a baud clock it does not list, observed on iris 2026-12-11) | `sccser.sys`; the HAL reports both ranges and the debugger's port so stock `Serial` leaves them |
| Display, a child of the multifunction adapter (observed: the video port's controller query finds nothing under the system node) | Controller, DisplayController | `SGI-NEWPORT` (ours; the PROM's own string is unread), the one display node, with no stand-in ahead of it | block below | `[Map.Display]`, which `ip22/setup`'s manifest extends with `SGI-NEWPORT` |

**Display data** (little-endian words): version 1; REX3 base `0x1f0f0000`; width, height, bits per pixel, bitplanes; XMAP9 mode in use; shadow base and size (0 if none). **Platform data** (system node): version; board (0 Indy, 1 Indigo2); Config at hand-off; CPU-config EEPROM word 17; `scsihostid`; boot-variable page address and size; restart marker address.

## 6. Shared crates

**`nt-bindings`** (`crates/nt-bindings`). Generated at build time from the DDK headers in the kit mirror, never committed (bindgen in the toolchain container, one cargo feature per allow-listed subset). The feature set is windo2's (section 1.2) plus `scsiport`, `ndis` and `videoport`. Layout tests: bindgen's assertions plus a check that clang's layout of the DDK's structs equals Rust's. The loader parameter block is not in the DDK; its offsets come from the requirements note and live by hand in the HAL crate, shared with windo2 and OrigiNT.

**`ip22hw`** (`crates/ip22hw`). Register access and the logic that must be host-testable, behind one `Backend` trait with three implementations: real MMIO (`global_asm!`), recording, and iris trace. Primitives are `read32`, `write32`, `mc32`, `dev8`, `sync` and a bus-error probe, with no lane or word-swap switch (the section 3 rules are fixed). The chip register blocks and their logic live in one crate per chip (`crates/mc`, `hpc3`, `ioc2`, `ds1386`, `eeprom`, `newport`, `seeq8003`, `wd33c93`; see the [crate table](../../README.md)). `ip22hw` keeps the `Hw` backends, the memory map, timer calibration, the adapters that let the chip crates see a `mmio::Block`, and the recorder their tests run over ([README](../../crates/ip22hw/README.md)). The layer, HAL and every miniport depend on it, so each chip has one implementation and one set of host tests.

## 7. Firmware

### 7.1 Chain

| Stage | Runs | Does |
|---|---|---|
| Stock PROM | ROM, big-endian | initialises memory, MC, HPC3, SCSI, Newport; autoloads the stub from the volume header |
| BE stub | RAM, big-endian ELF | reads the environment and tree through ARCS, stages payloads, remaps RAM, flips the CPU |
| Reset-path patch and hook | PROM image | applied at load time by iris's hash-pinned `prom_patch` option; jumps to the layer if the hand-off marker is present, else runs the stock flip and leaves everything as the PROM had it (observed in iris; [hand-off](indy-firmware-handoff.md)) |
| Indy layer | RAM, little-endian | ARC services, then `Execute` of `osloader` or `setupldr` |

**Two disks.** The PROM reads only the SGI volume header, NT's loaders only MBR disks, and both want sector 0. So the boot disk (SCSI ID 1) is a small volume-header disk holding the stub, the layer, the staged loaders, a RAM-disk image and `windy.cf`; the NT disk (ID 2) is an ordinary MBR disk; the CD, when present, is ID 4. The volume header has 15 directory entries with 8-character names (public `sgivol` convention), hence `windy.cf` and a short file list. A hybrid sector 0 is conceivable, but its partition table overlaps the MBR's (unknown). The PROM's `SystemPartition` and `OSLoader` point at the stub, never at NT. NT's loader scans each SCSI disk's sector 0 for a signature; the volume-header disk reports as unsigned, which is harmless.

### 7.2 The hand-off

The stub reads banks, `console`, `eaddr`, `scsihostid` and the tree through ARCS. It stages the layer, the loaders and a RAM-disk image at **bank-relative offsets chosen so that after the remap they sit at their link addresses** (a bank moved to base 0 keeps its contents: `osloader` staged at bank offset `0x600000` appears at physical `0x600000`). It writes the hand-off block, each word in the slot a little-endian load reads it from ([3](#3-byte-order-and-ip22hw)), flushes caches (ARCS `FlushAllCaches`), writes MEMCFG, and calls the PROM's own flip routine, found by SHA-256 of the image: IP24 5.3 Rev B10 at `0xbfc0a810` (feasibility note and spike trace), IP22 5.3 Rev E at `0xbfc01f00` (PROM page, which says the IP24 code was not compared); both observed in iris. The spike used banks of 128, 128, 128 and 64 MiB with MEMCFG `0x7f207f00` and `0x7f402f60`, so the stub's own bank did not move. That value also overlaps the Indigo2's EISA memory window, so an IP22 run must not use it.

**Single-bank machines.** With one bank (an Indy with one group of SIMMs), more than the stub's code disappears at the `MEMCFG` write. Its stack and data (all at `0x08xxxxxx`/`0x88xxxxxx`) go too, dirty primary-cache lines for the old addresses write back to nothing, and the flip routine's callees (`0xbfc01ff4`, `0xbfc02070`) may use the stack; they were not read for that. So the remap and flip run from the patched ROM's free area (1.5 KiB on IP24: observed), called by the stub (inferred), with **their own stack at the new address before the write** and caches flushed last. Neither spike exercised this (four banks, and the moved one held no stack); milestone 2 adds a one-bank run.

The routine toggles two bits of CPU-config EEPROM word 0 and writes `WR_ST`. The CPU restarts little-endian in the PROM's reset path, which the patch redirects (the stock path stays when no marker is set). The restart is a cold CPU reset, so the layer initialises both primary caches by index-store-tag and the TLB, clears Status.BEV and installs exception handlers in RAM (inferred: the PROM's vectors run big-endian data code).

**The MC's endian bit.** The MC's LITTLE bit must match the CPU or "the machine will not work", and is set from the EEPROM's first bit (established, MC 5.1). It is bit 18 (the MC specification and NetBSD agree; Linux's header names bit 17, which the chips page does not use; chips `cfd642ee`). The stock flip stores a whole-register `0x10000`, which clears the bit, and whether the MC re-reads it on `WR_ST` is **unknown** (the PROM's routine assumes it). So the layer sets bit 18 itself (`mc::with_little`), at the even word, before anything else touches the MC, and logs what it reads back.

**RAM.** The bank to move gets base 0. Banks keep the spec's order (largest at the lowest base, else "holes or overlap": established, MC 5.12), and no bank may reach `0x1f000000` (a 128 MiB bank 3 at `0x18000000` ran over device space and the PROM read back no-ops: observed, iris). **Base 0 is accepted by iris and unknown on the MC**: the spec gives the range to the alias and EISA memory without saying which decode wins. If the MC refuses it, the fallbacks are a loader linked elsewhere (`osloader` is a stripped ECOFF with no relocation table, so rebasing is binary patching: unknown) or our own loader.

### 7.3 The Indy layer of devarc

Rust, `no_std`, little-endian, in the `devarc` branch beside the O2 and IP27 layers; ARC data builders are devarc's, the hardware is `ip22hw`. It provides the [arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md) section 3 call set: SPB at `0x1000`; the memory list in ARC numbers (the loader at 6 MiB; restart code, boot-variable page and shadow region FirmwarePermanent); the tree of [5.6](#56-the-configuration-tree); the console (SCC channel B always, Newport text when `console=g`); RTC time; and `Open`, `Seek`, `Read`, `Write` and `Execute` on raw devices. The entry state for NT is [4.1](#41-initialisation). The spike showed that 64-bit unaligned loads and stores must work in layer code and the CPU model, and that a loader that returns instead of exiting needs a return address supplied.

**Disks.** First a RAM-disk: the stub reads a disk image from the volume header and `partition(n)` is a window on it, enough to reach the kernel and the HAL banner. Then the real path: the miniport's polled WD33C93A reader on HPC3 DMA, 512-byte sectors (2048 for the CD), MBR parsing for `partition(n)`. NT's loaders read FAT, NTFS and CDFS themselves through byte-granular `Seek` and `Read` on the raw partition (observed, spike: 85 reads on `partition(1)`), so **the layer has no file-system code**.

**Arguments and the SYSTEM hive.** `argv` and `envp` come from the boot-variable page seeded by `windy.cf` (`OSLOADER`, `SYSTEMPARTITION`, `OSLOADFILENAME`, `OSLOADPARTITION`, `OSLOADOPTIONS`, console, `LASTKNOWNGOOD`); the NT disk is `scsi(0)disk(2)rdisk(0)partition(1)`. In the spike, `osloader` read all 188 KiB of the staged file and then reported `\WINNT\system32\config\SYSTEM` missing or corrupt ([spike](../research/spike-indy-nt-path.md)). That file was the CD's text-mode setup hive, without the `Select` key and control sets the loader scans for (inferred, untested). The development hive is an **installed** one: the magnum-installed disk of the [Jazz trace](../research/spike-magnum-arc-trace.md), copied to durable storage first and edited offline in a container (hivex) to add our `Services` entries (SCSI miniport, Start 0) and drop or ignore the Jazz boot drivers (inferred), with `HAL=` in `OSLOADOPTIONS` for the first runs. Milestone 2's first test is that this swap moves the loader past the hive. Setup identifiers follow windo2 5.2, copied from the shipped Jazz entries when the builder is written; the stock substring patterns (`*Jazz`, `*Duo`, `*R94`..) cannot match `SGI-IP22`, and the Indy's computer string is the first capture.

## 8. What iris needs

Each item is needed before the milestone that cites it; a test iris cannot fail is host-only until then.

1. **A complete little-endian CPU.** (Doubleword-invariant memory is done on iris's `indy/nt` branch, 1996021a0; the rest stands.) The spikes mirror sub-word lanes, unaligned forms and doubleword halves in the interpreter. Remaining: FP loads and stores, `LL/SC` and `LLD/SCD`, the JIT's inline memory paths, user-mode `Status.RE`, snapshots, and the mode as per-CPU state fed by the MC's reset hook. Test: a non-palindromic constant through every access form, interpreter against JIT. **Memory is doubleword-invariant** (section 3): after a big-endian store of `0x11223344` at X and `0x55667788` at X+4 (X a multiple of 8), a little-endian word load at X reads `0x55667788`, a byte load at X reads `0x88` and at X+7 reads `0x11`. Devices keep the `a^3`/`a^2` rule.
2. **HPC3 DMA endian.** The channel endian bit swaps only 16-bit transfers (8-bit SCSI and Ethernet ignore it) and `GIO_MISC` is stored and ignored. A DMA byte stream should land at canonical lane `(A & 3) ^ (3 * channel_endian)` and descriptors follow the descriptor bit, so **a mis-set bit fails**: one test each for SCSI, Ethernet and PBUS. Sent to the iris owner.
3. **MC.** EEPROM word 0 drives CPU reset order and the LITTLE bit (position unresolved); `WR_ST` re-reads, `WRST` does not; document what `SIN` does to RAM and EEPROM. **Even-word addressing is accepted, not enforced:** `Mc::read32` does `offset & !4`, so both words answer. The odd word should fault, or the system-ID test cannot fail.
4. **MEMCFG base 0.** Accepted today. Document as **model behaviour, an approximation**: limitation (the MC may not decode a bank there), evidence (none), discriminating test (store and load at `0x600000` after a base-0 write, failing under the stock map), independent review. Keep a bank from covering `0x1f000000` and up, or fault overlap as the MC does (bus error, MC 5.12). A switch that resets `MEMCFG` on `WR_ST` lets the hook's rewrite (4.8) be tested.
5. **Reset-path patch** as a documented, hash-checked loader option for the two known images, not a guest-visible feature.
6. **Count/Compare** at half the CPU clock reaching IP7, a `Compare` write clearing it; 8254 counter 2 at 1 MHz and the MC RPSS counter coherent with it, all on one cycle-counted clock (item 10).
7. **NT's generic R4000 path**: LLAddr, 48 TLB entries, 64-bit operations in 32-bit kernel mode, harmless `cache` operations.
8. **IOC and device byte rules.** The IOC `read32` must replicate the byte (it zero-extends, hiding a word read of INT3). The IOC, SCC and WD33C93A decoders drop the low two address bits, so `+0` and `+3` both work; only HPC3 battery RAM and the EEPROM decode the lane (`offset & 3 == 3` after the CPU mirror), so battery RAM stays the sole lane test on iris until they do. The SCC clock is modelled at 10 MHz.
9. **Interrupt injection.** The `ioc` monitor command is `status | ticks`. Add `ioc raise <group> <bit>` so milestone 4 can force local 0 and local 1 sources (local 0 is reachable through `sendkey`; local 1 has no source a run can drive).
10. **Deterministic runs and frame hash**, owned by the iris determinism work. Milestones 3, 4, 6, 7 and 8 wait for it or restate their numbers against `ci_clock`, iris's cycle-counted timers (commit `a9f651e66`). That Count/Compare and the RTC second share a time source is unconfirmed, and the 100-ticks test flakes if they do not.
11. **HPC3 and WD33C93A fidelity** (sent to the iris owner): the HPC3 last-byte erratum (HPC3 2.5.2) is not modelled, so a chain without the extra descriptor passes; no bus-free interrupt follows Select-and-Transfer (the miniport tolerates it).

## 9. Milestones and acceptance tests

Nothing is done on a build alone (windo2 7); a guest test's wall-clock cap is three times its first measured run, and a timeout is inconclusive until rerun with headroom. Loops are windo2's 5.6. The patched CD is used at the setup milestones only.

| # | Name | Content | Acceptance on iris |
|---|---|---|---|
| 1 | Image shape | HAL with `.pdata`; `ip22hw` host tests (lane rules, chain builder with final EOX, WD33C93A layer, RTC pivot, cache calls, interrupt tables) | export list equals `halfxs.dll`'s; every import resolves; regenerated `.pdata` equals the shipped section for `halfxs` and `halr98b`; host tests pass; stock-PROM `hinv -t -v` captures stored |
| 2 | Hand-off and loader | stub, patch with `MEMCFG` rewrite, RAM-disk layer, installed hive | serial log shows the stub, `Config.BE = 0`, a store and load at `0` and `0x600000`, the layer's SPB; **`osloader` makes 13 of 13 distinct ARC calls** past the hive and enters the kernel; the same run with one bank (`banks = [64, 0, 0, 0]`) reaches the layer |
| 3 | Banner | HAL phase 0 | one banner line with board, MC and IOC revisions, CPU part and Count rate within 1 percent of iris's clock (item 10), on SCC B and Newport; no bug check before the missing-boot-device one |
| 4 | Clock and interrupts | clock ISR, demultiplexers | boot reaches bug check `0x7B`; 100 `tick` lines per RTC second within 1 (item 10); a spurious 8254 interrupt is counted, not fatal; sources raised with `ioc raise` (item 9) arrive with the right vector and IRQL; INT3 status is read by byte |
| 5 | Disk | polled layer reader; miniport; boot-start smoke driver | the layer reads the same sectors as the RAM-disk; the smoke driver reads sector 0 and a file and prints a pass line; the DMA pattern across page boundaries is host-only until item 2; boot proceeds until only display and keyboard are missing |
| 6 | Text setup | Newport miniport, two-port keyboard tree, patched CD with staged `setupldr` | the hardware summary decodes (OEM font, screen dump) to our computer, display, keyboard and pointer lines; a scripted key passes the licence **and a mouse byte on the shared vector does not reach the keyboard ISR**; setup formats, copies and restarts through `WR_ST`; refresher pass time recorded |
| 7 | Installed boot, GUI setup | boot variables in the permanent page across the restart | the layer reads them after the restart, the loader runs from the installed disk, GUI setup's first window matches a golden crop hash |
| 8 | Desktop | mouse, 8 bpp, shutdown, restart | the test application's rectangles read back and a click changes one; taskbar and Start menu match goldens; Restart returns through the layer; Halt reaches "safe to turn off" |

Later, each its own plan: 24-bit RGB, R5000 then IP22 runs, class B and C caches, EISA, RAM above 256 MiB, a hybrid disk.

**One test per unknown**, written to fail if the policy is wrong, not the model. Can fail on iris today: the byte lane (a battery-RAM byte written with `sb` at `+0`, read back, then at `+3`; other chips are host-only until item 8), the `i8042prt` command offset (a command byte reaches the 8042 through two one-byte ports; milestone 6) and the year pivot (set 2039, then 2040). Host-only until the named iris item: MC even word (system ID at `+0x18` against `+0x1c`; item 3), DMA endian (a mis-set bit reverses a known stream; item 2), final EOX (a chain without the extra descriptor loses the last byte; item 11, host-only on the chain builder) and IOC word access (`read32` of INT3 local status returns the byte replicated; item 8). `WR_ST` and `MEMCFG` (restart with the model resetting `MEMCFG`) needs item 4's switch. The SCC clock (loopback at the derived rate) cannot fail while the model assumes 10 MHz.

## 10. Risks and unknowns

| # | Item | Rating | Effect | What settles it |
|---|---|---|---|---|
| 1 | Does the MC decode a bank at base 0, and what becomes of the alias | unknown (iris: approximation) | no RAM at 6 MiB; the loader cannot run | store and load at `0x600000` after a base-0 write on an Indy (the owner has none) |
| 2 | Hand-off on hardware: ROM patch, EEPROM write, MC re-read of its LITTLE bit on `WR_ST`, bit 17 against 18, whether `WR_ST` resets `MEMCFG` | unknown | the path is emulator-only; if `WR_ST` resets `MEMCFG`, a restart finds no marker and falls to the PROM menu | hardware, or a second MC document |
| 3 | Byte lane `+0` for a little-endian CPU on every 8-bit chip | inferred | every 8-bit register | capture on a little-endian R4x00 Indy |
| 4 | `i8042prt` with two ports and a shared interrupt | observed (ports); inferred (shared ISRs) | fallback port driver | milestone 6 with a mouse byte |
| 5 | Single-bank remap: stack, dirty lines, the flip routine's callees | unknown | the one-bank Indy cannot start | milestone 2 one-bank run |
| 6 | Indy PROM tree strings and peripheral children | unknown | `[Map.*]` lines, input matching | `hinv -t -v` capture, milestone 1 |
| 7 | NT's generic R4000 path on R5000 and R4600; `osloader` is not relocatable | unknown | early crash; loader fallback | first boots on iris's R5000 |
| 8 | A mis-set DMA bit and a missing EOX descriptor pass in iris | observed | bug hidden until hardware | iris items 2 and 11 |

## 11. Sources and exposure

The [plan](../plan.md); [windo2](windo2-nt-platform.md), [OrigiNT](origint-nt-platform.md) and the [little-endian O2 design](o2-little-endian.md); research notes `spike-indy-nt-path`, `spike-indy-endian-iris`, `ip22-ip28-feasibility`, `nt4-mips-requirements`, `arcs-vs-nt-arc`, `halr98b-reading`, `spike-magnum-arc-trace`; chips `07d75a13` `platforms/ip22/prom-software.md`; the Indy MC, HPC3, IOC and REX3 specifications and the DS1386, WD33C93A and Z85C30 datasheets (the last two read only for the facts cited in 5.1 and 5.4); the shipped `I8042PRT.SYS` with the Library's `i8042prt.dbg`; Linux `arch/mips/sgi-ip22`, `arch/mips/mm/sc-ip22.c`, `drivers/scsi/sgiwd93.c`, `drivers/net/ethernet/seeq/sgiseeq.[ch]`, `drivers/video/console/newport_con.c` (not re-read for this revision); iris `src/dev` and the two spike notes. Not read: the Seeq 8003 datasheet (unreadable text layer), the R4600 manual (not held).

Exposure: no IRIX source, restricted store, leaked Windows source or Windows Research Kernel was opened. iris's comments cite IRIX kernel file and symbol names in places; they were read incidentally for register behaviour and none is carried here. The MC, HPC3, IOC and REX3 specifications carry SGI confidentiality banners and are read as published manuals under the project rule.
