# OrigiNT: the NT 4.0 platform layer for the SGI Origin 200, Origin 2000 and Onyx2 (IP27, R10000)

Status: built and run on QEMU's `sgi-origami` branch, not on hardware. The Origin 200 and the one-node Origin 2000 reach the
NT desktop, and the two-processor Origin 200 and two-node Origin 2000 pass 64 of 64 runs each ([Origin notebook](../notebooks/origint.md), 2026-11-24).
Unattended NT Setup also runs from the CD to the installed desktop on the Origin 200, the one-node Origin 2000 and the two-node Origin 2000
(`origin200-setup`, `origin2000-setup`, `origin2000-mp2-setup`, one run each (two for the last), ending on System Properties and Windows NT Diagnostics; [shared notebook](../notebooks/shared.md), 2026-11-26).
It is the IP27 counterpart of the [windo2 design](windo2-nt-platform.md) and reuses its
toolchain, loops, install path and many HAL parts by reference. Revised after the [independent
review](../research/review-origint-nt-platform.md), which disassembled the shipped NT 4.0 MIPS kernel and
drivers. OrigiNT lives in the shoji repository. Names are placeholders.

Firmware route (owner direction 2026-11-26; [authentic-firmware, section 1.2](authentic-firmware.md#12-the-near-term-rung-chain-loading-from-the-stock-prom)
and [chain-load](chain-load.md)): **stock PROM plus chain loader (target)**: the stock PROM boots a big-endian shim from a volume header,
which reflashes a dual-order boot block and our little-endian entry, clears mode-word bit 15 and cold-resets, and our entry runs the stage's
front-end and the layer (the hardware's replay of the word is inferred). **devarc at the reset vector (proven, kept as the bring-up tool)**: the stage
runs in place of the PROM with an emulator byte-order property, which is how the desktop was reached. **Rebuilt PROM (final route)**: the IP27
and IP35 rebuilds of the [PROM pipeline](prom-rust-pipeline.md). The firmware sections below predate this order; where they call the
shim-and-restart route interim or emulator-only, read it with this note.

Ratings are the six of QEMU's SGI manual pages: **established** (a published specification states it), **observed** (a
shipped binary, capture or command run shows it), **software expectation** (a public driver or manual assumes it),
**inferred**, **approximation** and **unknown**. Choices carry no rating. "Spike" is the [Origin 200 NT path
spike](../research/spike-origin200-nt-path.md) (QEMU `31bd5b20a13`, spike branch), "chips" is our reading
repository at `738d9874`, "Bridge spec" is the Bridge ASIC specification rev 4.0.

## 1. Scope and shape

Stages, in order, each a QEMU boot with a stated acceptance test ([section 8](#8-milestones-and-acceptance-tests)): (1)
**Origin 200, one CPU**: the IP29 board, one node, the Hub wired straight to a Bridge (widget 8); (2) **Origin 2000, node
0**: the same Hub and BaseIO with a Crossbow between them; (3) **both CPUs of a node**.

Out of scope: more than one node, R12000 beyond the notes below, Onyx2 graphics (Onyx2 is the Origin 2000 board set, headless
or with a PCI VGA-class card), audio, USB, power management, NUMA-aware memory, the L1 controller and the router fabric. Real
hardware is not a concern yet.

| Piece | Role | Stock, adapted or new |
|---|---|---|
| HAL (`hal.dll`) | all 69 HAL exports, R10000 caches, Hub interrupts and clock, Bridge PCI, restart, RTC | new |
| `ql10wnt.sys` over `scsiport.sys` | ISP1040 SCSI | stock ([5.1](#5-1-scsi)) |
| IOC3 keyboard and mouse port driver | PS/2 on IOC3 | new |
| `serial.sys` on the IOC3 UARTs | serial ports | stock, untested ([5.3](#5-3-serial-ports)) |
| `dc21x4.sys` or `amdpcn.sys` with a PCI NIC; IOC3 Ethernet NDIS miniport | network | stock first; IOC3 later, new |
| `vga.sys` with a PCI VGA card, else a new display miniport | display | headless first ([5.5](#5-5-display)) |
| Firmware: handover shim and minimal ARC layer | boot NT's loader | new ([6](#6-firmware)) |

**Build, install and loops are windo2's:** Rust `no_std` in the shoji toolchain container ([windo2
1.2](windo2-nt-platform.md#1-2-language-and-build)), the patched CD and `nt` subcommands ([5.1 to
5.5](windo2-nt-platform.md#5-install-path)) and the four development loops
([5.6](windo2-nt-platform.md#5-6-development-loops)). The target differs: little-endian MIPS III, 32-bit pointers (KX clear),
soft float; `ld`/`sd` are legal in 32-bit kernel mode on the R10000 (**observed**, spike). OrigiNT adds only a machine entry
(`origin200`, `origin2000`) and the shim image to `nt run`. Setup from the patched CD needs a display and keyboard, so it
runs at the setup milestones only.

## 2. What OrigiNT assumes from the Bridge little-endian change

The QEMU Bridge model follows Bridge's documented little-endian system mode (Control bit 9, `SYS_END`, Appendix A.2 of the
Bridge spec), not the address-invariance rule the O2 uses. A separate change implements it, with the device windows covered
in both I/O and memory mode; its manual page owns B1 to B5 and supersedes this table. Each assumption below is one named
constant or one test.

| # | Assumption | Basis | Where it bites |
|---|---|---|---|
| B1 | With `SYS_END` = 0 and the swap bits clear, a little-endian CPU access of 1, 2, 4 or 8 bytes through a device window, in I/O mode or in memory mode, reaches the device at natural lanes: byte *a* is PCI byte lane *a* mod 4 | Bridge spec A.2.2 Tables 89 to 96, from OCR (**inferred**; not cross-checked against page images) | every stock PCI driver |
| B2 | Configuration space is a swap-clear window with natural lanes (no `offset ^ (4 - size)` correction) | the change's page (**approximation**); the spec does not say whether configuration cycles follow `SYS_END` | `ConfigLane` constant |
| B3 | A 32-bit master's byte at PCI address *A* lands at RAM byte *A'*, byte-address-invariant, through the 32-bit direct-mapped window; the change uses the swap bits with sense reversed. Descriptors in RAM are little-endian | spec p.99 and A.2 (**inferred**); never run | ISP queues, NIC rings |
| B4 | `SYS_END` can be cleared by a big-endian read-modify-write; the clear, the PROM's PCI assignments and RAM survive the CPU-only restart | **observed**, spike (Control `0x7f0033ff` to `0x7f0031ff`, BAR0 kept) | handover ([6.2](#6-2-near-term-a-shim-on-the-stock-prom-handover)) |
| B5 | Bridge's own 32-bit registers sit at the slot offset `+0` for a little-endian CPU | the change's page (**approximation**) | HAL init, interrupts |
| B6 | The PCI-side regions follow B1 in the Bridge window ops. At `31bd5b20a13` `qlogic-isp` and `sgi-ioc3` already declare `DEVICE_LITTLE_ENDIAN`; only the Hub and Crossbow regions are `DEVICE_BIG_ENDIAN` | **observed** declarations | tests at every width |
| B7 | A device window's number need not equal the card's device number, and one card can take two windows, one per mode | Table 42 ties a window to a device register and nothing read ties it to IDSEL (**inferred**) | the window allocator ([4.8](#4-8-pci-and-bus-address-translation)) |

ATE, flash, SSRAM and packet windows keep the big-endian arrangement and are not used. `BridgeRegLane` defaults to 0.

**Hub registers** are not covered by the change. The model gives a little-endian CPU a byte-reversed 64-bit Hub register
(**observed**, spike: `0x3000021000000000` against `0x0000000010020030`); hardware likely preserves a doubleword's value
(**inferred**, R10000 lane rule). OrigiNT swaps through one constant, `HubRegSwap`, default on, and asks the model owner to
decide ([7](#7-what-qemu-s-origin-models-need), item 3). The same holds for the Crossbow.

## 3. The machine as NT sees it

| Physical | How the HAL reaches it | What | Rating |
|---|---|---|---|
| `0` to `0x1fff_ffff`, node 0 RAM | KSEG0 cached, KSEG1 uncached | RAM at page 0 as NT needs; more banks above | software expectation |
| `0x0100_0000` I/O space | KX window | own node's Hub registers (`PI` at `+0`, `MD +0x200000`, `II +0x400000`, `NI +0x600000`); `PI_RT_COUNT` at `+0x30100` | software expectation; chips Hub page |
| `widget << 24` I/O space | KX window for the HAL; one wired 16 MiB page for drivers | widget small window (16 MiB): the Bridge face at widget 8 on both machines, its registers, configuration space and device windows | software expectation; Origin 200 **observed** (console address) |

Hub big windows carry one BAR, RAD4's BAR2; other PCI goes through Bridge device windows ([4.8](#4-8-pci-and-bus-address-translation)).

A 32-bit kernel cannot form I/O-space addresses itself. KSEG1 is attribute 3 (uncached memory) and never reaches a widget
(**observed**, spike: a KSEG1 read of the Bridge ID took a bus error). NT's 32-bit PTE is loaded with `lwu`, so every mapped
page has the uncached attribute field (EntryLo bits 63:62) zero, attribute 0 (Hub special), not I/O (**inferred** from the
refill template). A TLB entry written with `dmtc0` in kernel mode with KX clear can carry the I/O attribute and reaches the
Hub and Bridge (**observed**, spike: `0x6d20004c`). So no page `MmMapIoSpace` builds reaches a widget and the HAL supplies
the path ([4.3](#4-3-reaching-devices)). Node 0 owns physical `0` to `0xffff_ffff`; node *n* sits at `n << 32` (M mode:
**software expectation**; two real Origin 200 captures report M mode).

## 4. The HAL

Everything in [windo2 section 3](windo2-nt-platform.md#3-the-hal) not about CRIME, MACE or GBE applies unchanged: export set,
phases, PCR fields, the `IrqlMask` and `IrqlTable` scheme, interrupt entry stubs, `HalReturnToFirmware`, the `KdPort*`
routines, stall and `KeQueryPerformanceCounter` structure. This section gives the IP27 values and what differs.

### 4.1 Register access and byte order

One crate, `ip27hw`, issues every MMIO access ([windo2 3.1](windo2-nt-platform.md#3-1-register-access-and-byte-order)):
`hub64` (with `HubRegSwap`), `bridge32` (`BridgeRegLane`), `pci_cfg8/16/32` (`ConfigLane`) and plain `read8/16/32/64` for
device space (natural lanes, B1). Uncached accesses are ordered and non-speculative (**established**, R10000 manual); `sync`
follows only a store that must complete first.

### 4.2 Initialisation

Phase 0, in order:

1. `Prcb->MajorVersion == 1` check, as windo2. Read the **platform configuration data** ([6.1](#6-1-what-origint-needs)):
   board kind, widget numbers, nasid, CPU slices, IOC3 pin, memory banks. Nothing is probed blindly: a dead Crossbow link
   times out.
2. `KeNumberTbEntries` = 64 and `KeNumberProcessIds` = 256 (**observed**: the kernel sets 64 for implementation `0x09`).
3. PCR tables ([4.4](#4-4-interrupts)), `DataBusError` and `InstructionBusError` routines (decoding `PI_ERR_STATUS0` and
   `PI_ERR_INT_PEND`), `KeSetCacheErrorRoutine` with the NEC pattern (decode `CacheErr`, log, bug-check).
4. Verify the Bridge: ID and `SYS_END` = 0, clear any device swap bits. Mask and clear every interrupt source the shim may
   have left armed ([6.1](#6-1-what-origint-needs)) before Status.IE is ever set.
5. Calibrate Count against `PI_RT_COUNT` ([4.5](#4-5-clock-and-timers)).
6. `HalDispatchTable` (version 1), `KeSetTimeIncrement(100000, 10000)` (**observed** in the shipped HALs); banner on the IOC3
   UART with HAL name, Hub and Bridge identities, node, CPU slice and measured Count rate.

Entry state (Status `0x20000000`, caches defined, TLB initialised, IRQL HIGH) is a firmware duty ([6](#6-firmware)). The
firmware's K0 becomes the cache field of every PTE (**observed**; the stock word has K0 = 5); the HAL does not change Config.

### 4.3 Reaching devices

Two mechanisms, by use. The HAL patches no NT code.

**(a) KX window: every HAL-internal access.** `io_ld(pa)` and `io_sd(pa, v)`: save Status, write the fixed value `0x20000080`
(CU1 and KX; IE, the interrupt mask, EXL and ERL all clear, so the window is not interruptible), hazard nops as NEC, one `ld`
or `sd` at the xkphys I/O address `0x9200_0000_0000_0000 | pa`, restore Status. It is NEC's `HalpReadPhysicalAddr`
(`halr98b.dll` `0x8002113c`) with the I/O attribute in place of attribute 0 and 64-bit accesses (**observed**, [halr98b
reading](../research/halr98b-reading.md) section 2 and the review). It needs no virtual address, no TLB entry
and no mapped memory. A stray TLB miss inside the window is serviced, not fatal: NT installs `KiXTbMiss` at `0x80000080`,
which handles sign-extended compatibility addresses and sends others to `KiInvalidUserAddress` (**observed**, review). It
stays a leaf anyway. NMI and cache error remain possible; a data bus error inside it is a HAL bug. Cost: two `mtc0 Status`
per access, reported at milestone 3 as an instruction count (QEMU has no timing).

**(b) A wired 16 MiB page onto the Bridge small window: every driver access.** No 32-bit PTE can carry the I/O attribute
(EntryLo bits 63:62), so no page `MmMapIoSpace` builds reaches a widget. NT's own contract gives the HAL a way round:
`HalTranslateBusAddress` may return AddressSpace = 1, "already a usable kernel pointer, map nothing", and the three stock port
libraries honour it (**observed**, disassembly of build 1381: `VIDEOPRT.SYS` `pVideoPortGetDeviceBase` tests bit 0 and skips
`MmMapVideoDisplay` and `MmMapIoSpace`; `NDIS.SYS` `NdisMapIoSpace` and `SCSIPORT.SYS` `ScsiPortGetDeviceBase` skip
`MmMapIoSpace` on any non-zero value; the replan records the addresses). The HAL returns exactly 1, for memory and port
addresses alike, and a pointer into the page it wires itself (`ip27/hal/src/wired.rs`):

- **Virtual range.** At `HalInitSystem` phase 1, when `MmMapIoSpace` works, the HAL maps 64 MiB less 4 KiB at a physical
  address outside RAM (the widget's own, `0x0800_0000` for widget 8), keeps the 32 MiB-aligned half and returns the rest
  with `MmUnmapIoSpace`. A configuration that needs a second entry (an XIO PCI carrier's Bridge, then a big-window BAR as well)
  maps 96 MiB less 4 KiB and keeps the 64 MiB that are 32 MiB-aligned (`wired::reserve_pairs`). The kernel's page table then holds PTEs for a range the TLB always answers, so nothing is ever
  loaded from them. If the pool cannot give 64 MiB the HAL stops with its own bug check (`0x4f524947`, parameter 1 = 6).
  Observed on the uniprocessor kernel with 128 MiB: the pair-aligned range came back at `0xf6000000`.
- **Entry.** Wired entry 4, the one the kernel leaves (`KiFlushRandomTb` flushes from Wired upward, so no kernel flush
  touches it; entries 2 and 3 are the kernel's: entry 2 on every context switch, entry 3 for `MmMapVideoDisplay`, which the
  stock port libraries no longer call). PageMask 16 MiB, global, valid, dirty, cache algorithm 2, UC = 1. The even page maps
  the Bridge small window (`widget << 24`), the odd page is invalid until a second window needs it. The pages go in this order, two to
  an entry from entry 4: the BaseIO Bridge's small window, a carrier Bridge's small window if there is one, and the page of a big-window BAR if there is one.
- **Every processor.** `HalInitializeProcessor` writes the same entries on each processor, after the kernel's start-up flush
  of the fixed entries; the translated pointers are the same on both, so nothing is synchronised later. The entry does not
  change after start-up: only the Bridge's own window registers do, and those are not in the TLB.

The refill rewrite and the `KeFillLargeEntryTb` stub of the first design (bit 35 as a device mark, three patched kernel
paths, build-1381 addresses) are gone.

What it costs, and what it does not do:

- **User-mode device mappings stop working.** `VideoPortMapMemory` with a process handle goes through `ZwMapViewOfSection`
  and builds ordinary PTEs. `originfb.sys` takes the system-space path only, and `framebuf.dll` under it draws through the
  kernel's pointer.
- A driver that calls `MmMapIoSpace` on a translated address without testing the returned address space breaks (`serial.sys`
  and `vga.sys` are unchecked). `originkbd.sys` is ours and tests it.
- **Wired budget.** Each 16 MiB page is half an entry. Per processor, Wired after `HalInitializeProcessor`:

  | Configuration | Pages | Entries from 4 | Wired | During a page flush | State |
  |---|---|---|---|---|---|
  | Origin 200, BaseIO Bridge only | small window | 4 | 5 | 6 | **observed** (`origin200-desktop`, `origin200-mp-desktop`) |
  | Origin 2000, BaseIO only | small window | 4 | 5 | 6 | **observed** (`origin2000-desktop`) |
  | Origin 200 with RAD4 | small window, BAR2 slice | 4 | 5 | 6 | **observed** (`origin200-desktop`: Wired 5 is derived from the entry count; the RAD4 reaches the desktop through the odd page) |
  | Origin 2000, BaseIO and an XIO PCI carrier | two small windows | 4 | 5 | 6 | derived (the HAL serves the carrier as PCI bus 1, 4.8) |
  | Origin 2000, BaseIO, carrier and a RAD4-KM on it | two small windows, BAR2 slice | 4, 5 | 6 | 7 | **observed** (`origin2000-desktop` and `origin2000-mp2-desktop`: entry 4 maps widgets 8 and 12, entry 5 the Hub big window page, on both processors) |

  A host test asserts the Wired the first row names after the HAL's install and `wired::wired_for` states the others; the Origin checks run
  `bootcheck tlb` over a `mips_tlb_write` trace: the HAL writes entry 4 and nothing below it, nothing else writes entry 4
  after the kernel's last flush of the fixed entries, and every processor holds the same entries. The page-flush window of
  [4.6](#4-6-r10000-caches) raises Wired by one for the length of the operation and sits at the index Wired names, so it is
  always above the HAL's permanent entries.
- **The HAL owns their consistency.** No kernel flush clears a stale HAL entry. The entries never change after start-up, so
  there is nothing to keep consistent on this machine; a design that retargets one must rewrite it on every processor.

Rejected: patching `scsiport`, `videoprt` or NDIS to call a HAL mapping routine (three Microsoft binaries edited on the
patched CD); permanent KX; KSEG1 (wrong attribute); a kernel refill and large-entry rewrite (the first design: it patched
code at fixed build-1381 addresses in two kernels).

### 4.4 Interrupts

The Hub delivers to Cause lines (software expectation: Linux `hubpi.h`; the model leaves IP6 Hub errors unmodelled). The IRQL
levels are the DDK's: `NTDDK.H` for MIPS defines `IPI_LEVEL` 7, `POWER_LEVEL` 7, `SYNCH_LEVEL` 6, `PROFILE_LEVEL` 8 and
`HIGH_LEVEL` 8 (**observed**, review). Only the clock level is a choice.

| Cause line | Hub source | OrigiNT use | IRQL | Stage |
|---|---|---|---|---|
| IP0, IP1 | software | APC, DPC (kernel) | 1, 2 | 1 |
| IP2 | pending bank 0 (levels 0 to 63) under this CPU's `PI_INT_MASK0` | every device interrupt from the Bridge | 3 | 1 |
| IP3 | pending bank 1 (levels 64 to 127) under `PI_INT_MASK1` | IPIs | 7 (`IPI_LEVEL`) | 3 |
| IP4, IP5 | real-time, profiling comparators | fallback clock; profile unused (exports stub) | 7 | 1, later |
| IP6 | Hub errors | log and bug-check | 7 | 1 |
| IP7 | CP0 Count/Compare | system clock | 7 (choice; windo2 uses 7, NEC keeps IP7 at 8) | 1 |

IRQL must not decrease with the line number (the kernel takes the highest pending line: **inferred**; the shipped HAL tables
are monotone). By windo2's rule (a line is masked at and below its own IRQL) `IrqlTable`, the Status mask bits left enabled
at IRQL 0 to 8, is `ff fe fc f8 f8 f8 f8 00 00` (**inferred**; IRQL 4 to 6 carry no line, and `SYNCH_LEVEL` code masks only
IP0 to IP2 so an IPI still preempts it). Milestone 3 reads the clock and `HalpIpi` entry convention from `NTKRNLMP.EXE`'s
paths and changes this table only if they differ.

**Bridge pin to Hub level to vector.** A Bridge pin raises a Hub level by an XIO write to the node's `PI_INT_PEND_MOD`
(`level` in bits 6:0, bit 8 set or clear: software expectation; the model implements it). `INT_ADDR(pin)` holds the level in
bits 7:0 and address bits 17:8 and a shared pair names the target (**established**, Bridge spec Table 35). The HAL chooses
**level = 16 + pin** (clear of the Hub's fixed first-bank bits 0 to 6, cross-call bits included), writes `INT_ADDR`,
`INT_DEV` (the device behind each pin, for read-buffer flushing), sets `INT_MODE` bit *i* so the Bridge sends a clear packet
when the pin deasserts, and enables the pin in `INT_ENABLE`. Vector = `0x20 + level`; `HalEnableSystemInterrupt` sets the
pin's `INT_ENABLE` bit and the level's bit in this CPU's `PI_INT_MASK0`. A pin follows the device level, so a source is
cleared in the device and the Hub bit drops with the clear packet; the HAL writes nothing to the Hub to acknowledge it
(**software expectation**, verified by an interrupt-storm test). `HalAssignSlotResources` writes the chosen pin number into
each card's Interrupt Line byte, so `HalGetBusData`, NDIS and `scsiport` see one value and `HalGetInterruptVector` needs no
slot context.

| Source | Bridge pin | Hub level | Vector | IRQL | Stage |
|---|---|---|---|---|---|
| ISP1040 device 0, 1 (INTA) | 0, 1 | 16, 17 | `0x30`, `0x31` | 3 | 1 |
| IOC3 Ethernet (INTA, device 2) | 2 | 18 | `0x32` | 3 | later |
| IOC3 SuperIO output: serial, keyboard and mouse, real-time | 3 on the Origin 200, 4 on a BaseIO board | 19 or 20 | `0x33`, `0x34` | 3 | 1 |
| Option slots, devices 5 to 7, INTA (Origin 200 only) | 5 to 7 | 21 to 23 | `0x35` to `0x37` | 3 | with the card |
| CPU A, B interprocessor interrupt | none | 64, 65 | `0x60`, `0x61` | 7 | 3 |

Levels 64 and 65 are in the second bank, where the firmware reserves an unnamed block: check them against the stock PROM's
`PI_INT_MODIFY` writes and `PEND1` reads on the model first. ISP1040s use the ordinary INTA rule (an **approximation** in the
model); the IOC3 SuperIO pin is 3 on the Origin 200 and 4 on a BaseIO (software expectation: Linux
`bridge_setup_ip29_baseio`, `bridge_setup_ip27_baseio`); option-card INTB uses device number XOR 4 (OpenBSD: software
expectation). The configuration data carries the IOC3 pin. The HAL keeps an enable shadow of the IOC3's `SIO_IR`
demultiplexer (status `+0x1c`, enable set and clear `+0x20`, `+0x24`) and services serial, keyboard and mouse (bit 22) and
Ethernet from status AND shadow. Whether keyboard and UART interrupts use the Ethernet pin or the SuperIO pin is **unknown**
(one test per source).

### 4.5 Clock and timers

- **System clock:** CP0 Count/Compare on IP7 at 10 ms, the windo2 ISR logic. The R10000 gives Count/Compare IP7 with no
  external-pin option (**established**, R10000 manual), so windo2's mode-bit hazard does not arise.
- **Count rate and stall:** Count ticks at half the pipeline clock (**established**). Measured, not assumed: zero Count, read
  `PI_RT_COUNT` (1.25 MHz: **software expectation**, OpenBSD and the PROM), wait 2500 counts, read Count, average four runs.
  `StallScaleFactor` comes from the same calibration. `KeQueryPerformanceCounter` is `PI_RT_COUNT`, shared by the node's
  CPUs, so it needs no per-CPU accumulator.

- **Fallback and profile:** the Hub RT comparator on IP4 (`PI_RT_COMPARE_A/B` at `0x108`, `0x110`, pending cleared by a zero
  write to `0x120`, enable at `0x140`) if Count/Compare fails to reach IP7 in a model. Profile exports succeed and do
  nothing.

### 4.6 R10000 caches

Reuse the NEC structure ([halr98b reading](../research/halr98b-reading.md) sections 1 and 7): sizes from the
PCR words the kernel copies from the loader block, page operations through a temporary entry at the Wired index,
`KeFlushWriteBuffer` as `sync`. Three differences:

- **Index operations run both ways always.** NEC tests `PRId` implementation `0x09`; OrigiNT issues each at address and
  address + 1 (way is address bit 0, **established**, R10000 manual p.189) on every part, with Status forced to `0x20000000`.
- **No secondary instruction cache.** `cache 0x2`/`0x12` are undefined on the unified secondary cache. The firmware reports
  only a `SecondaryDcache` node (ARC type 6), so the loader never fills the secondary-I PCR fields.
- `HalZeroPage` uses plain 64-bit stores (no Create Dirty Exclusive on the R10000). NEC's unexplained five-`nop` padding
  after index operations stays in a named constant (**unknown**). QEMU models no caches (**observed**, spike), so cache
  routines are checked by host unit tests against a recording `ip27hw` backend, as in windo2.

### 4.7 DMA and coherence

The Origin is cache coherent (**software expectation**: Linux selects no non-coherent DMA for IP27). As NEC does for a
coherent board, OrigiNT calls `KeSetDmaIoCoherency(7)` (bit meanings **inferred**), returns at once from `HalFlushIoBuffers`
for DMA and builds common buffers from cached pool. Stale lines after DMA are **unknown** on hardware and untestable in the
model.

Bridge maps PCI `0x8000_0000` to `0xffff_ffff` to system memory through the 32-bit direct map (**established**, Bridge spec
Table 41), so a page at physical *P* below 2 GiB has PCI address `0x8000_0000 + P` with the offset register at the PROM's
value (the HAL reads it). `HalGetAdapter` returns a scatter/gather bus-master adapter; `IoMapTransfer` and
`HalAllocateCommonBuffer`'s `LogicalAddress` both return `P + 0x8000_0000` (the second is what `ScsiPortGetUncachedExtension`
is expected to use; not traced). Common buffers come from memory below 2 GiB.

**Memory the direct map does not reach is mapped through the translation table.** The direct window is 2 GiB at one offset, so
on a two-node Origin 2000 it covers node 0's memory and a page of node 1 (physical 4 GiB and up) is out of its reach. PCI
`0x4000_0000` to `0x7fff_ffff` is translated: PCI bits 29:12 index the Bridge's 128 internal entries (control bit 21 clear for
4 KiB pages), each holding the page's address in bits 47:12, the Hub's widget in 11:8, and the coherent (1) and valid (0) bits
(**established**, Bridge spec tables 51 and 52, and the Linux and OpenBSD register headers). The 128 entries are the map
registers: `HalGetAdapter` reports at most 64 to a driver, `HalAllocateAdapterChannel` hands a run of them to the driver's routine
(queueing requests until a run is free, under a kernel spin lock) and acts on its `KeepObject` or `DeallocateObject` answer,
`IoMapTransfer` writes the entries for a run the direct map does not reach and returns one contiguous bus address for the
whole span, and `IoFreeMapRegisters` clears them. A run inside the direct map takes no entry. **Approximation**: whether a
little-endian processor stores a 64-bit entry byte-reversed is not in the specification; the HAL follows what the QEMU Bridge
does (`bridge::ATE_STORE_REVERSED`).

**The IOC3 swaps DMA words.** The HAL clears every Device register's swap bits at phase 0, so DMA is a byte stream, which suits the
little-endian ISP1040. The IOC3's Ethernet engine reads and writes descriptors big-endian, and QEMU's IOC3 model reverses each
aligned 32-bit word of its DMA view (the Bridge's clear swap bit undoes that in a big-endian system, which is why IRIX and Linux leave
the bits clear for it). Behind the little-endian Bridge the model read `cmd 0x0002103c` as `0x3c100200`; the HAL now sets the IOC3
slot's two DMA swap bits and the driver stores big-endian descriptors and byte frames. **Approximation**: the chip's own lane
placement is unknown, and the choice rests on the model's composition and on OpenBSD's and Linux's use of the bits.

### 4.8 PCI and bus address translation

**PCI memory and I/O go through Bridge device windows, except a BAR too large for one (below).** A device window is an address selector
(Bridge spec Table 42: `DEV_IO_MEM` and `DEV_OFF` per window register, 1 MiB granule, 2 MiB for devices 0 and 1) and lives
inside the 16 MiB small window at `widget << 24` (`0x0800_0000` for widget 8), so no Hub table entry is involved. The PROM
already programs them (spike: device 0 = `0x18001082`, memory mode, `DEV_OFF` `0x082`) and the model implements both modes
(`device_window_io`, `device_window_mem`). By B7 one card takes two windows, one in I/O mode (`DEV_IO_MEM` = 0, `DEV_OFF` =
PCI I/O address bits 31:20) and one in memory mode, so legacy VGA fits: I/O `0x3c0` is in the window for `DEV_OFF` 0, memory
`0xa0000` in a second window for `DEV_OFF` 0.

The HAL keeps a window allocator: eight windows, each a 1 MiB aligned PCI range and a space bit; windows the PROM programmed
stay until `HalAssignSlotResources` moves their BARs. `HalTranslateBusAddress(PCIBus 0, ...)` returns the window's address in
the small window plus `(address & 0xfffff)` as a pointer into the wired page of
[4.3(b)](#4-3-reaching-devices), with address space 1, for memory and port addresses alike. The PROM's BARs (Origin 200: ISP1040 BAR0 `0x08200001` I/O, BAR1 `0x08200000` memory; IOC3
BAR0 `0x08600000`: **observed**, spike) are kept if they fit; otherwise `HalAssignSlotResources` assigns from the free range
and sets I/O, memory and bus-master enable.

**Configuration space** is direct: device *d* (0 to 7) at widget `+0x20000 + d * 0x1000`, function *f* within it (Bridge spec
Table 43: **established**; the function stride is not in the text read, **unknown**, so milestone 5 reads function 0 only).
The HAL answers "no device" for devices 8 to 31 untouched (`scsiport` scans 32). An empty slot returns all ones in the model;
on hardware a master abort may raise a bus error or the Bridge error interrupt (**unknown**), so the HAL masks the PCI error
causes and clears them around each probe, as the PROM does (**software expectation**). Origin 200 devices: 0 and 1 ISP1040, 2
IOC3, 3 a placeholder skipped without a read, 5 to 7 option slots (**observed**; 3 **inferred**). The Origin 2000 BaseIO has
IOC3s at 2 and 6, RAD1 audio at 7 and no option slots (QEMU `baseio.rst`).

**A BAR larger than a device window goes through a Hub big window, not a device window.** A device window is 1 MiB (2 MiB
for devices 0 and 1), so a 16 MiB BAR such as RAD4's BAR2 cannot sit behind one, and remapping windows a slice at a time
defeats a linear frame buffer. The HAL instead writes one memory-space entry of the local Hub's `IIO_ITTE` table (I/O offset
`0x01000000 + 0x400160 + 8 * n`, n = 0 to 6, leaving entry 0, which the PROM uses for widget 0): bits 4:0 the slice, bits 11:8
the Bridge's widget, bit 12 clear. The Bridge's translated window at widget offset `0x40000000` is PCI memory from address 0,
so for a BAR at PCI address P below 1 GiB and 16 MiB aligned the slice is `2 + (P >> 29)` and the window's I/O-space address is
`0x20000000 * (n + 1) + (P & 0x1fffffff)` from the I/O base. The odd page of the wired pair ([4.3(b)](#4-3-reaching-devices))
maps that 16 MiB and `HalTranslateBusAddress` returns a pointer into it, again with address space 1. The layout is **software
expectation** (Linux `asm/sn/io.h`, QEMU `hub.rst`), the Bridge's large range **inferred** (`bridge.rst`); QEMU's qtests reach
RAD4's BAR2 through such an entry (pull request an earlier change, landed on `sgi-origami` as `017bd61a8a8`). **Built and observed** (`bridge::pci::plan_big`, `hub::big`): at
phase 1 the first processor finds a present card with a 2 to 16 MiB memory BAR, writes it at PCI `0x30000000`, aims window 1 at slice 3
of the Bridge and every processor maps the window with the odd page of its wired pair. `HalTranslateBusAddress` returns a pointer into
that page for any address in the BAR, `HalAssignSlotResources` keeps the BAR where it is, and `rad4.sys` draws NT's desktop through it
on QEMU's `origin200` (`fcb8415d77e`). One such BAR is placed; a second needs another pair.

**A second Bridge is a second PCI bus.** The Origin 2000's XIO PCI carrier (slot 2, widget 12) holds its own Bridge, so it is PCI bus 1: its
device windows, its PCI address space and so its BAR packers are its own. The stage describes it as a second `PCI` node (key 1) in the
configuration tree, which is what makes `videoprt` call a PCI display miniport for bus 1 (with one `PCI` node it asked for bus 0 only: **observed**),
and appends the carrier's widget and slot mask to the platform words. `HalGetBusData`, `HalTranslateBusAddress` and `HalAssignSlotResources`
then answer for bus 1 from the carrier's own state; the carrier's small window is the second page of the wired range, and a big-window BAR on it
the third (4.3(b)). Interrupt pins on the carrier are not routed, so a card there gets no interrupt resource, and the Bridge's direct map and DMA are not set up
for it: a RAD4 needs neither. **Observed** with QEMU's RAD4-KM in the carrier (`io2-pci-0`, PCI device 0): the stage puts BAR2 at PCI `0x30000000`
behind Hub big window 1 aimed at widget 12, the HAL paints its boot text and STOP screens there, and `rad4.sys` finds the card on bus 1. The carrier's device
numbers 0 to 2 are the model's approximation (QEMU's `pci-expansion` page), not a measurement of a real carrier.

### 4.9 Crossbow (stage 2)

The Origin 2000 puts a Crossbow between Hub and BaseIO: BaseIO is Crossbow port 0, widget 8, so the same `0x0800_0000` window
as the Origin 200 (machine pages: **software expectation**). The HAL leaves the PROM-trained links alone and reports widget 0
and port 0's link status in the banner; the configuration data says widget 0 is a Crossbow, since on an Origin 200 it answers
with the Bridge's identity (**observed**, model). The Bridge's interrupt and direct-map target is the Hub's widget number as
the Crossbow numbers it: the HAL reads the Hub's widget id (`+0x400020`, low four bits: **established**, chips), compares it
with what the PROM left, and writes only the per-pin address and vector. Without a PROM that register holds its reset value,
1 (**observed**, QEMU under devarc), so when the platform words leave the Hub's widget to the HAL (`0xff`) the HAL reads the
Crossbow's link status registers (widget 0, a 32-bit read at slot offset 4, byte-reversed) and takes the one port besides
BaseIO that is up, 9 on the one-node deskside (**observed**; `ip27hw/src/xbow.rs`). The Hub's own widget does not answer a
read through its own Crossbow in the model (a bus error), so its identity cannot be checked; with several candidates the HAL
believes the Hub's register if it names one that is up, and otherwise stops with a bug check naming the ports that are. A PCI carrier in
XIO slot 2 (widget 12) is a third port that is up; the platform words name its widget, and the search leaves it out as it does the BaseIO's. The bus error routine may decode the Crossbow error
word (bits 27:24 name the failing port; **inferred**, its datasheet has suspended clearance).

### 4.10 Restart, RTC, environment and console

| Item | Design |
|---|---|
| Restart, reboot | flush caches, store the whole-Hub reset (`NI_PORT_RESET` bit 0 with the other bits the PROM writes: `0x81`) and spin: the PROM and Linux do the same (**observed**, chips; Linux `ip27-reset.c`). The machine restarts big-endian, the PROM netboots the shim ([6.2](#6-2-near-term-a-shim-on-the-stock-prom-handover)) and the harness repeats the handover. Halt prints "safe to turn off" and spins with interrupts off |
| Calendar clock | the ST M48T35 on the IOC3 byte bus select 0, IOC3 `+0x80000`, clock in the top eight bytes of its 32 KiB (`+0x7ff8` to `+0x7fff`): **established** for part and window (chips prom-environment), **software expectation** for the registers. BCD, byte accesses, no century byte: years 70 to 99 are 19xx and 0 to 69 are 20xx (the PROM's rule is **unknown**) |
| Boot variables | the same part holds the PROM's environment behind one rotating-XOR checksum over `0x0e` to `0x7fd1`. `OSLOADER`, `OSLOADPARTITION`, `OSLOADFILENAME`, `OSLOADOPTIONS`, `SYSTEMPARTITION` and `AUTOLOAD` map onto fixed fields; the HAL writes them and recomputes the checksum with the PROM's rule. `COUNTDOWN`, `FWSEARCHPATH`, `LASTKNOWNGOOD` and `LOADIDENTIFIER` have no field (the free space is **unknown**), so the stage keeps them in a small file on the system partition, reached through the handoff area. `HalSetEnvironmentVariable` never calls the ARC vector |
| Console | the IOC3 UART (SuperIO window `+0x20178` port A, `+0x20170` port B, byte registers at stride 1: **established**, chips ioc3 page), polled, for `HalDisplayString` and the `KdPort*` routines, honouring `/BAUDRATE` |

### 4.11 SMP (stage 3)

- **Start.** `HalStartNextProcessor` follows the NEC code: find a restart block with ProcessorReady set and ProcessorStart
  clear, fill its save area, set ProcessorStart (**observed**, halr98b reading 3.1). The shim parks CPU B on that block and
  leaves `PI_CPU_ENABLE_B` alone: a released CPU would start at the big-endian reset vector. (Built on devarc: QEMU starts both
  CPUs at the reset vector and devarc parks the second on its block; see the notebook entry on the multiprocessor kernel.)
- **Identity and IPI.** CPU slice from `PI_CPU_NUM` (`+0x20`, 0 for A: **observed**, spike); Count/Compare per CPU on its own
  IP7; `KeUpdateRunTime` on CPU B, `KeUpdateSystemTime` on A. `HalRequestIpi(mask)` writes level 64 or 65 (bank 1, unmasked
  only on the target) through `PI_INT_PEND_MOD`; the handler clears it and calls `KeIpiInterrupt`, as Linux does with its own
  levels (**software expectation**). The Hub's cross-call registers are not modelled and not used.
- **Limits.** NT's interlocked sequences may meet the rev 2.6 LL/SC erratum Linux works around (**unknown**; QEMU cannot show
  it). MTTCG is advertised only for the big-endian target (**observed**, feasibility section 5), so two little-endian CPUs
  run round-robin.

## 5. Drivers

### 5.1 SCSI

No driver was run; the evidence is imports, strings and the review's disassembly of shipped NT 4.0 MIPS files.

**`ql10wnt.sys`: stock.** The shipped `TXTSETUP.SIF` has `[Map.SCSI]` `ql10wnt = *QL10WNT` (line 3133) and `[SCSI.Load]`
`ql10wnt = ql10wnt.sys,4`, so an ARC `ScsiAdapter` node whose identifier contains `QL10WNT` selects it with no CD patch,
unlike windo2's `aic78xx` (**observed**). Its PCI ID is the ASCII strings `1077` and `1020` in `.data` at `0x12e74`, matching
the model and the Origin 200's `0x10201077` (**observed**). All 14 imports are from `SCSIPORT.SYS`; it uses no
`ScsiPortReadRegister*` and accesses registers only with `ScsiPortReadPortUshort` and `ScsiPortWritePortUshort`, plain
`lhu`/`sh` through the pointer from `ScsiPortGetDeviceBase` (**observed**): the port-pointer route of
[4.3(b)](#4-3-reaching-devices) at 16-bit width, needing B1 in I/O mode and B3. It downloads RISC firmware from its `.data`
by mailbox commands; the model accepts a download and never executes it, and its mailbox set comes from other drivers, so the
NT driver's sequence is untested: milestone 5 probes the shim's own commands and milestone 4 carries the rest of the risk. If
the stock driver cannot run, the fallback is a new Rust miniport on `scsiport` (chips `isp1040`, the `qlogic-isp` model).

### 5.2 IOC3 keyboard and mouse: new

The IOC3 has a keyboard and mouse controller, not an i8042: control at `+0x9c`, receive at `+0xa0` and `+0xa4`, transmit at
`+0xa8` and `+0xac`, one shared interrupt (`SIO_IR` bit 22), 32-bit registers (**software expectation**, chips ioc3 page).
`i8042prt.sys` reads 8042 ports, so a new port driver exports what `kbdclass` and `mouclass` expect, as [windo2
4.2](windo2-nt-platform.md#4-2-keyboard-and-mouse-new-port-driver) does, with a set-2 to XT scancode table. The Origin 200
and BaseIO-G have the controller (software expectation, Linux `ioc3.c`); the model has it (`sgi-ioc3-kbc.c`).

### 5.3 Serial ports

The IOC3 port is a 16550 with byte registers at stride 1 in the SuperIO window, what stock `serial.sys` expects at its
default stride (software expectation: windo2 4.4). Its `SerialController` ARC node declares an I/O-port resource, so it takes
the [4.3(b)](#4-3-reaching-devices) route if `serial.sys` honours a returned address space (not verified). Whether the PIO
path interrupts through `SIO_IR` bits 6 and 15 or only the SuperIO pin is **unknown** (IRIX uses a DMA ring: **observed**,
chips). Verdict: `ioc3ser.sys` ([`drivers/ioc3ser`](../../drivers/ioc3ser)), a polled driver installed as `serial.sys`. On QEMU it moves a
4 KiB file both ways over the Origin 200's COM1 ([shared notebook](../notebooks/shared.md), 2026-11-24). Stock `serial.sys` never touched the IOC3's
UART in a 330 s trace there, so it was not used; the byte-lane cause is inferred. The Origin 2000 has not run it. The debug port and console need only
polled access and are the HAL's.

### 5.4 Network

**`ioc3net.sys`, ours, over the IOC3's Ethernet MAC: observed.** On QEMU's `origin200` with the Jazz-made install's TCP/IP (192.0.2.1/24)
bound to it, NT's `ping -n 10` to a host on a tap device got ten replies and the host's `ping -c 10` got ten from NT. The driver is
an NDIS 3.0 miniport (the chip logic is [`ioc3-eth`](../../crates/ioc3-eth), written from OpenBSD's `iec(4)` and Linux's `ioc3-eth`; the
OID answers are [`ndis-eth`](../../crates/ndis-eth)). What the run taught, each by a failed boot: `ndis.sys`'s `NdisMMapIoSpace` fails before it reaches the HAL when the adapter's key lacks `BusType`
and `BusNumber` (the disk builder gives `BusType` 5; whether the Jazz adapter's 0 would do was not tried);
`NdisMAllocateSharedMemory` returns NULL until a bus master has asked for map registers, which is what creates the DMA adapter; INTA of the IOC3 is
the Bridge pin of its device number (the HAL's bus level is the pin plus one); and the IOC3's DMA needs the swap bits of 4.7. The station
address is a `NetworkAddress` registry value: the chip's one-wire part is not read. Stock `amdpcn.sys` and `dc21x4.sys` remain untried
and are no longer needed for the Origin 200.

### 5.5 Display

Headless is the default: `HalDisplayString` goes to the UART and a boot-start smoke driver reports over serial. When the stage's configuration tree has a RAD4 display controller, the HAL also paints the blue boot text on it ([the boot display design](hal-boot-display.md)). With a PCI
display: `s3.sys` is out (it imports `VideoPortInt10` and `VideoPortScanRom`, an x86 BIOS call only NEC's HAL carries:
**observed**); `cirrus.sys` imports no `Int10` but uses port, banked-memory and `VideoPortSetTrappedEmulatorPorts` calls
(**observed**). **`vga.sys` is tried first, before any new miniport**: it is on the media, imports no `Int10`, only port,
register and `VideoPortMapMemory` calls and `VideoPortSetTrappedEmulatorPorts` (**observed**, review), and setup's loader
names it already. QEMU's `VGA` decodes I/O `0x3c0` and memory `0xa0000`, reachable through two device windows (B7). **Observed: it does not
work.** With the first design's frame-buffer refill in place `vga.sys` still made 44 port accesses and sets no mode, and its 128 KiB window
at `0xa0000` would have needed the large-entry stub for a device that is not a frame buffer; the stub is gone and the window would now be a pointer like any other. The fallback is built:
`ip27/video` is `originfb.sys`, a miniport for the same card's Bochs VBE interface (frame buffer in BAR0, 16-bit mode
registers in BAR2 at `0x500`, no legacy port) under stock `videoprt.sys` and `framebuf.dll`, one mode, 800x600 at 16 bits.
QEMU needs two writes the BIOS does on a PC, both in BAR2: VGA attribute index bit 5 (`0x3c0` at `+0x400`), without which it
draws nothing, and the frame buffer's byte order (`+0x604`, `0x1e1e1e1e`), which it otherwise takes from the target, so that
every pixel came out byte-swapped. The logon screen appears on the Origin 200 and on the one-node Origin 2000.

**`rad4.sys`, ours, for the PsiTech RAD4: observed.** The Origin 200's desktop check now runs on a RAD4 in slot 5 at 1280x1024, 32 bits a pixel,
under stock `framebuf.dll`, which draws straight into the card's BAR2 through the HAL's big-window page (4.8) with no shadow. The miniport programs the
PLL, the horizontal and vertical timing banks, the RGB561's tables and the plane mask in the order PsiTech's IRIX driver does (the
[`rad4`](../../crates/rad4) crate, from the psitech repository's reading of that driver); QEMU's model is the test bench. All 13 modes are offered; no
hardware pointer, interrupt or DMA. **The Origin 2000's display is a RAD4-KM in the XIO PCI carrier: observed** (2026-11-25): `origin2000-desktop` and
`origin2000-mp2-desktop` reach the logon dialog and the desktop at 1280x1024x32 with System Properties and winmsd naming `SGI-IP27`, the HAL's boot text and a
deliberate STOP screen are legible on it, and the same `rad4.sys` is used (the access ranges are requested with the card's own device id, `0105`).
Ruling 7 names the card cage and ruling 8 allows PsiTech's own Origin 2000 card; PsiTech's owner's guide pairs the RAD4-KM with the Origin 2000
(QEMU's `psitech-rad4` page rates that established). The Origin 200 multiprocessor, serial and network checks keep the Bochs VGA fixture.

## 6. Firmware

### 6.1 What OrigiNT needs

The contract is windo2's ([windo2 6.1](windo2-nt-platform.md#6-1-by-milestone)), with these IP27 differences:

- **A 32-bit little-endian System Parameter Block at physical `0x1000`** with a vector of at least `0x8c` bytes and the ARC
  call set of [arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md) section 3. The stock IP27 PROM places a
  **64-bit** ARCS block there (**observed** at `0x1004`, spike), and NT's loaders index four-byte entries, so it is unusable
  before any byte-order switch.
- **Entry state:** little-endian CPU, KX clear, Status `0x20000000`, caches defined, TLB initialised, Config the stock word.
- **Quiet devices.** After the PROM the Hub has masks and pending bits set (second-bank bits serve as mailboxes), RT
  comparators may be armed, the Bridge `INT_ENABLE` and IOC3 `SIO_IES` hold PROM values, and the ISP1040's RISC state may be
  up. The shim resets the ISP1040 it polled (NT's driver downloads its own firmware) and leaves the IOC3 as the PROM left it;
  HAL phase 0 clears the other three before enabling interrupts (4.2 step 4).
- **Memory:** RAM at page 0; the PROM's low-memory structures (`0x1000` to `0x11000`: **observed**, ip27-feasibility 6)
  marked firmware-temporary after the shim has copied what it needs; a free block for the loader at 6 MiB.
- **Configuration tree:** primary caches and one `SecondaryDcache`, FPU, the SCSI adapter, disks, the IOC3 serial, keyboard
  and pointer controllers, and the **platform configuration data** as little-endian words on the system node: board kind,
  Bridge and Hub widgets, nasid, CPU slice count, IOC3 interrupt pin, boot-variable handoff address, memory banks.
- `Open` of `scsi(0)disk(n)rdisk(0)partition(m)`, byte-granular `Read` and `Seek`, `cdrom` with 2048-byte sectors, FAT and
  ISO 9660 readers, `Execute` of `osloader`/`setupldr` as little-endian ECOFF at the link address, console ids 0 and 1
  pre-opened with the 8-bit CSI the loaders emit.

Identifiers (placeholders): root system identifier `SGI-IP27`, with one patched `[Map.Computer]` entry mapping it to the
OrigiNT HAL; `QL10WNT` matches the stock `[Map.SCSI]` line; keyboard and pointer identifiers are new (not `PCAT_ENHANCED` or
`PS2 MOUSE`).

### 6.2 Near term: a shim on the stock PROM handover

This is now the target route and is being built as the chain loader ([chain-load](chain-load.md)). Its restart differs from the
harness restart described in step 2: the shim writes the dual-order boot block and our little-endian entry into free flash, clears the
mode word's bit 15 and cold-resets, so the CPU comes up little-endian through the hardware's replay (inferred) and no emulator property
is needed. The netboot below stays a way to run the shim without a disk.
The stock IP27 PROM runs to its menu in the model and has done the hard part (memory, Hub, Crossbow, Bridge, PCI assignment,
console). A big-endian stage loaded on it can hand over to a little-endian stage with Bridge, IOC3 and RAM state intact
([spike](../research/spike-origin200-nt-path.md), **observed** in the model).

1. **Big-endian stage** (`shim-be`, ELF64, **netbooted** from a host TFTP directory through QEMU's user networking, as the
   PROM loads Linux and OpenBSD: **observed**). A PC MBR and an SGI volume header both need sector 0, so the shim cannot
   share the NT disk, which keeps its PC MBR; the PROM never reads it. The network path and boot variables are set once in
   the harness's NVRAM image; that netboot works for this ELF on the Origin 200 model is **inferred**. Using ARCS64 the shim
   reads memory descriptors, configuration tree, environment, time and KLCONFIG, writes a handover block in RAM as
   little-endian words (the platform configuration data), clears `SYS_END` with a big-endian read-modify-write (B4), writes
   back all cached lines, prints a marker line on the console and stops.
2. **Restart.** The harness (`tools/launcher nt run`) waits for the marker line and a QMP stop, sets the model's emulator-only
   properties that restart the CPUs little-endian at an entry address in RAM (landed: `x-cpu-byte-order` and
   `x-restart-entry`, QEMU `bee53b3eb8f`, with the translated-block flush), then resumes. The guest cannot trigger it: a guest-writable register would invent hardware. The
   entry address replaces the reset vector, so the PROM image is not patched.
3. **Little-endian stage.** For bring-up this is the development-only ARC loader (shoji branch `devarc`, in progress, never
   shipped); this design requires of it, on this machine: the polled IOC3 console, a polled **ISP1040 driver**, an MBR
   parser, **FAT and ISO 9660 readers**, the 32-bit SPB and ARC vector, configuration tree and memory descriptors,
   environment from the handover block and boot-variable file, `Execute`/`Load` of the NT loaders, and the CPU B park loop.
   The stock PROM is unreachable after the BE stage.
4. **Restart of NT** is the whole-Hub reset ([4.10](#4-10-restart-rtc-environment-and-console)): the machine comes back
   big-endian, the PROM netboots the shim again, and the loop repeats.

Open: the PROM's `Load` limits for a netbooted 64-bit ELF. On hardware this path has no counterpart yet. The Launcher `docs/datasheets/origin2000-cpu-reset-mode.md` shows the R10000 mode word `0x1211a785` in node flash at `0x64`,
loaded from the system data bus at power-on and preserved by a soft reset, so the hardware route is a flash word with the
endian bit clear plus little-endian code in the same flash; the Hub is **inferred** to drive it. The long-term firmware is
the rebuilt PROM of the [PROM pipeline](prom-rust-pipeline.md), which removes the handover.

## 7. What QEMU's Origin models need

1. **Bridge little-endian mode** per section 2 (B1 to B7), with non-palindromic tests at every width through an I/O-mode and
   a memory-mode device window, a configuration dword and the ISP1040 mailbox; a log line naming any ISP mailbox command the
   model rejects.
2. **Emulator-only restart of the CPUs little-endian** with the translated-block flush, as a reviewed machine option with
   an optional entry address, documented as not hardware: landed as `x-cpu-byte-order` and `x-restart-entry` (QEMU
   `bee53b3eb8f`). Starting little-endian from reset is the long-term path.
3. **A decision on Hub and Crossbow 64-bit registers for a little-endian CPU** (value-preserving or byte-reversed); OrigiNT
   works with either.
4. **PCI option cards on `origin200`** (`-device` of `pcnet`, `tulip`, `VGA`, `bochs-display` at devices 5 to 7; not tried),
   the **IOC3 keyboard and mouse** fed by `sendkey` and pointer events, **two CPUs on one node** (`-smp 2`), and NT within
   128 MiB (the model does not back an installed guest's map above that: **observed**, feasibility). Caches are not modelled,
   so cache and coherence code is tested on the host only.

## 8. Milestones and acceptance tests

A guest test has a wall-clock cap of three times its first measured run; a timeout is inconclusive until rerun with headroom.
Loops are windo2's [5.6](windo2-nt-platform.md#5-6-development-loops): L1 host directory as FAT partition, L2 offline
patching, L3 clone of an existing install, L4 debugger over serial. Milestone 5 runs before 3 and 4, from the little-endian
stage without NT.

| # | Stage | Name | Acceptance | Loop |
|---|---|---|---|---|
| 1 | 1 | Image shape | HAL builds with `.pdata`; 69 exports equal the shipped set; imports resolve; host unit tests for interrupt tables, level and vector arithmetic, BCD and year pivot, NVRAM checksum, window allocator, and cache calls against the recording backend | host |
| 2 | 1 | Handover | the stock PROM netboots `shim-be`; the harness sees its marker line, restarts the CPUs little-endian, the little-endian stage loads `osloader` from L1, and the loader prints its banner on the IOC3 UART; Config0 read by the stage shows little-endian | L1 |
| 3 | 1 | Clock, interrupts, restart | the banner prints Hub, Bridge, nasid and measured Count rate, within 1 percent of the Count frequency the harness configures on the model (its property is named on the machine page; unknown today), checked against `PI_RT_COUNT`; `tick` lines number 100 per `PI_RT_COUNT` second within 1; boot reaches bug check `0x7B`. Then `HalReturnToFirmware(Reboot)` makes the PROM banner reappear and the shim run again; a boot variable written by the HAL is read back by the stage after the restart; `HalSetRealTimeClock` then `HalQueryRealTimeClock` two seconds later reads within one second, before and after the restart. The KX-window access reports its instruction count | L1, L3, L4 |
| 4 | 1 | Disk | on the cloned install (a raw 1 GiB disk behind ISP1040 device 0), `ql10wnt.sys` boots NT from the SCSI disk. A boot-start smoke driver reads sector 0 and compares its hash with the host's, reads a named 1 MiB file through the file system and compares its CRC with the host's, reads 64 KiB into a buffer spanning three non-contiguous pages and compares it, and counts interrupts: equal to completed requests during the run, zero in ten idle seconds. It prints one pass line with the counts on UART B. A model rejection of an ISP mailbox command fails the milestone and the command is named in the model's log | L1, L2, L3 |
| 5 | 1 | Model assumptions | from the little-endian stage, no NT, each test written to fail if its assumption is wrong: a non-palindromic pattern at 1, 2, 4 and 8 bytes through an I/O-mode window to the ISP1040 (the 16-bit product-id register equals the qtest's value) and through a memory-mode window to the IOC3 scratch register; a configuration dword at device 0 reads `0x10201077`; the same ISP1040 reached through a window whose number differs from its device number (B7); the shim's own ISP mailbox sequence runs; a bus-master write seen from the CPU, using the ISP mailbox RAM-dump command as the initiator if the model implements its DMA (otherwise the row records the gap and milestone 4's disk read is the first DMA test) | host + guest |
| 6 | 1 | Console and keys | (a) stock `serial.sys` loads on the IOC3 port with a port-type resource and echoes a line sent from the harness; (b) the IOC3 keyboard driver delivers a `sendkey` sequence to the class driver and the smoke driver prints the scancodes | L3 |
| 7 | 1 | Text setup | with `vga.sys` and QEMU's `VGA` in an option slot (two windows, B7) and the patched CD: (a) display: a QEMU screendump taken at the welcome screen decodes, with the OEM font, to the setup title line, golden crop hash; (b) keyboard: `sendkey` Enter advances to the licence screen and F8 past it, each checked by decode; (c) disk: setup lists the 1 GiB disk with its size, creates and formats a FAT partition, copies files and asks to restart. The wall-clock cap is three times the first run | patched CD |
| 8 | 1 | Desktop and network | (a) the display path of milestone 7 under `framebuf.dll`: the test application's rectangles read back at 8, 16 and 32 bpp; (b) with `pcnet` and `amdpcn.sys`, then with `tulip` and `dc21x4.sys`, an ARP request and reply appear in QEMU's network dump | L3 |
| 9 | 2 | Origin 2000 node 0 | milestones 3 to 5 repeat unchanged in configuration on `origin2000` with one node, except the NIC test (no option slots); the banner reports a Crossbow at widget 0 and the BaseIO Bridge at widget 8; interrupts reach the Hub through the Crossbow; a forced bus error on a dead widget produces the HAL's decoded message | L1, L3 |
| 10 | 3 | Second CPU | with `NTKRNLMP.EXE` as the kernel, `KeNumberProcessors` is 2 (printed by the smoke driver); an IPI test runs a function on each CPU through `KeIpiGenericCall`-style paths; a TLB shootdown test remaps a page under a reader on the other CPU and sees the change; both CPUs take clock ticks; the disk test of milestone 4 runs while both are busy | L3 |

Later: more than one node. One test per unknown, each written to fail if the policy is wrong rather than the model: Bridge
register lane, configuration lane, Hub swap, the clock level, and, a read through the wired page compared with the KX-window read of the same address.

## 9. Risks and unknowns

| # | Item | Rating | Effect | What settles it |
|---|---|---|---|---|
| 1 | `serial.sys` may not honour a returned non-zero address space (`ndis.sys`, `scsiport.sys` and `videoprt.sys` do: disassembly; `scsiport` and `videoprt` also run) | `ndis.sys` observed in the binary only; `serial.sys` unknown | a NIC or serial port with a driver that maps the pointer again needs new code | `ndis.sys` and `serial.sys` on a model that has them; milestones 6 and 8 |
| 2 | Bridge A.2 tables read from OCR; device-window lanes in I/O mode, configuration cycles and register lane for little-endian | inferred / approximation | stock drivers and config reads | the Bridge change's manual page and milestone 5 |
| 3 | DMA in little-endian mode never run; the ISP mailbox sequence of `ql10wnt.sys` untested on the model | unknown | ISP queues, NIC rings, disk | milestones 5 and 4 |
| 4 | Clock IRQL and `HalpIpi` entry convention | unknown | stage 3 lost IPIs | reading `NTKRNLMP.EXE` at milestone 3 |
| 5 | Netboot of the shim ELF and PROM `Load` limits on the model; handover works only in the emulator; what drives R10000 mode bits at reset is unknown | inferred / unknown | shim placement; the shim path is model-only | milestone 2; the rebuilt PROM |
| 6 | R12000 takes the generic kernel path (no FrameMask write); LL/SC erratum on rev 2.6; NEC's `nop` padding | unknown | hardware or R12000 only | R10000 errata sheets (not read); a model R12000 |
| 7 | NT boot variables without PROM fields; two-digit RTC year rule | unknown | restart and clock date | the write-and-reboot test of milestone 3 |

## 10. Sources and exposure

Read: the [plan](../plan.md), the research notes (`ip27-feasibility`, the Origin 200 spike,
`nt4-mips-requirements`, `halr98b-reading`, `arcs-vs-nt-arc`, the review), [windo2](windo2-nt-platform.md), the [PROM
pipeline](prom-rust-pipeline.md); the Bridge ASIC specification rev 4.0 (OCR); the Launcher datasheets for the Bridge, BaseIO,
IOC3, Crossbow and Origin 2000 reset mode; chips `738d9874`; QEMU `hub.rst`, `baseio.rst` and the Hub and Bridge models at
`31bd5b20a13`; shipped NT 4.0 MIPS binaries and `TXTSETUP.SIF`. No IRIX source, leaked Windows source or restricted software
store was read. Not verified: the Bridge configuration function stride, address-space handling in `ndis.sys` and `serial.sys` at run time, and whatever in 5.3 and 6.2 rests on running guests.
