# windo2: the NT 4.0 platform layer for the SGI O2 (IP32, R5000)

Status: built and run on QEMU's O2 to a logged-in desktop through our rebuilt PROM, on the R5000 module (`o2-prom-desktop`) and the R10000 module (`o2-r10000-prom-desktop`), and through unattended NT Setup (`o2-setup`). Nothing has run on hardware ([O2 status](../status/ip32-o2.md), checked 2026-11-29; [O2 notebook](../notebooks/windo2.md)). Revised after an independent
[review](../research/review-windo2-nt-platform.md); the revision has not been reviewed again. It is the buildable design for the HAL, the drivers needed to install NT and reach a desktop, and the install path. windo2 lives in the shoji repository.
The firmware (a Rust rebuild of SGI's O2 PROM, [pipeline design](prom-rust-pipeline.md)) and QEMU's `o2` model are
separate efforts; [section 6](#6-what-this-layer-needs-from-its-neighbours) lists what windo2 needs from each. Names are
placeholders until the owner names them.

Firmware route ([authentic-firmware, section 1.2](authentic-firmware.md#12-the-near-term-rung-chain-loading-from-the-stock-prom)):
the O2 has no stock-PROM chain loader, since the stock big-endian PROM cannot run on a little-endian CPU. The target is a CPU module whose
mode PROM says little-endian (QEMU's `big-endian=off` at launch models that variant; it is never changed at run time) with our 1:1 Rust rebuild of the PROM built
little-endian and the ARC layer inside it. That is the primary route. The older route, our own bring-up firmware as the whole flash image (`o2-desktop`), is being retired. Remaining firmware work is in
[prom-rebuilds](../plans/prom-rebuilds.md).

Ratings are the six of QEMU's SGI manual pages (`docs/devel/sgi-manual-pages.rst` in the QEMU repository): **established**
(a published specification states it), **observed** (a shipped binary, capture or command run shows it), **software
expectation** (a public driver or manual assumes it), **inferred**, **approximation** (a stated model choice) and
**unknown**. "Binary" is the NT 4.0 build 1381 MIPS media, "spec" the CRIME 1.5, MACE 2.0 and GBE 1.1 specifications and
the NEC VR5000 manual, "chips" our reading repository at `815f5956`. Design choices carry no rating.

## 1. Scope and shape

### 1.1 What ships

| Piece | Role | Stock, adapted or new |
|---|---|---|
| HAL | `hal.dll` once installed; every HAL export the kernel and drivers use | new |
| PS/2 port driver (`macekbd.sys`) | keyboard and mouse on MACE | new |
| `crime.sys` miniport and `crime.dll` display driver | mode set and drawing into the GBE tiles, CRIME's drawing engine for fills and copies; under stock `videoprt.sys` ([4.3](#4-3-display)) | new |
| `aic78xx.sys` over `scsiport.sys`; class drivers, file systems, `videoprt`; `framebuf.dll` in Setup | SCSI and the rest | stock |
| Setup CD and disk builder | `tools/ntsetup` and `tools/bootcheck`; lays our files over the owner's NT CD | new |
| Ethernet (`macenet.sys`, not installed by any answer set yet), audio (`maceaud.sys`, [audio](audio.md)), serial (`maceser.sys`, installed by `ip32/setup`), OpenGL (`crimegl.dll`) | [4.4](#4-4-serial-and-ethernet), [O2 status](../status/ip32-o2.md) | new |

### 1.2 Language and build

All shipped code is Rust, `no_std`, built in the shoji toolchain container with the pinned nightly. The route is the one
proved in the [driver spike](../research/spike-rust-nt-driver.md): rustc writes Microsoft MIPS COFF and
`LINK32.EXE` 2.42 under Wine links it; a Rust driver loaded and ran on NT 4.0 build 1381 that way. Three gaps are work
items:

1. **No `.pdata`.** Neither rustc nor the converter emits function tables, and NT's unwinder needs them for non-leaf code.
   A post-link tool generates them from symbol sizes and a prologue scan; it is build tooling in shoji's own language and
   is not shipped. Test: regenerate `.pdata` for `halfxs.dll` and `halr98b.dll` from their `.dbg` symbols and diff it
   against the shipped section.
2. **Imports from `.def` files.** The DDK's `hal.lib` is rejected by linker 2.42 and `ntoskrnl.lib` gives a bad import
   table with two or more imports, so import libraries come from `.def` files (observed in the spike). The HAL's export
   list is a `.def` of the 69 names all 15 HALs on the media export (observed).
3. **One object, no C runtime.** `memcpy`, `memset`, 64-bit division and atomics come from `compiler_builtins` or from
   kernel imports (`ntoskrnl.exe` exports `memcpy`, `memmove`, `memset`; observed).

Target: little-endian MIPS II, 32-bit pointers, soft float, no gp-relative data, as in the spike. MMIO needs 64-bit loads
and stores, which MIPS II lacks. The unavoidable hand-written assembly lives in one `global_asm!` module: cache
operations, `ld`/`sd` helpers under `.set mips3`, TLB writes and the interrupt entry stubs ([3.4](#3-4-interrupt-routing)).

Out of scope: SMP (the three multiprocessor exports are stubs), R12000, VICE, video
in/out, USB, the parallel port, power management.

## 2. The O2 as NT sees it

| Physical | KSEG1 | What | Access |
|---|---|---|---|
| `0x00000000`, 256 MiB | n/a | low RAM alias | cached via KSEG0 |
| `0x50000000`, up to 768 MiB | n/a | RAM above the low alias: the full window at `0x40000000` plus the RAM offset, which only a TLB mapping reaches; the stage describes it as one free block | mapped |
| `0x14000000` | `0xB4000000` | CRIME CPU interface, memory control | aligned 64-bit only |
| `0x16000000` | `0xB6000000` | GBE | 32-bit |
| `0x18000000`, 32 MiB | `0xB8000000` | PCI low I/O | byte to 32-bit |
| `0x1f080000` | `0xBF080000` | MACE PCI bridge; `+0xcf8` CONFIG_ADDRESS, `+0xcfc` CONFIG_DATA | 32-bit |
| `0x1f280000` | `0xBF280000` | MACE Ethernet | 64-bit |
| `0x1f310000` | `0xBF310000` | MACE peripheral control: ISA status `+0x10`, mask `+0x18`; PS/2 at `0x1f320000` (keyboard `+0`, mouse `+0x20`); UST and compare timers at `0x1f340000` | 64-bit |
| `0x1f390000`, `0x1f398000` | `0xBF39....` | two 16550 serial ports, registers 256 bytes apart | byte |
| `0x1f3a0000` | `0xBF3A0000` | DS1685 calendar clock, one register per 256 bytes in byte position 7 | byte |
| `0x1fc00000` | `0xBFC00000` | boot flash; environment segment at `+0x4000`, `0x3f0` bytes | byte |
| `0x40000000` | n/a | RAM full alias | DMA only |
| `0x2_0000_0000` | n/a | PCI memory high window: CPU = PCI + `0x2_0000_0000` | needs a mapping |

Established from [o2-feasibility](../research/o2-feasibility.md) (CRIME Table 3-1), the MACE spec (9.3 and
its address figure) and the chips MACE page. Everything the boot needs is below 512 MiB, so the HAL uses KSEG1 with no TLB
entries for it, as the NEC reading shows for that HAL; RAM above the first 256 MiB (the full alias at `0x40000000` plus the offset) is reached
only through the temporary mappings the cache, zeroing and DMA code makes, which are host-tested and have not run in a guest. PCI device memory is the exception
([3.8](#3-8-bus-address-translation-and-pci)); the low PCI memory alias at `0x1a000000` is not used.

## 3. The HAL

### 3.1 Register access and byte order

NT drivers touch registers with plain loads and stores and no HAL hook swaps them (observed: DDK `NTDDK.H`,
`READ_REGISTER_*` are `volatile` accesses). So the HAL and every windo2 driver use one crate, `o2hw`, and nothing else
issues an MMIO load or store.

**The rule is read from the machine.** What CRIME and MACE do for a little-endian CPU is unknown on hardware, and
two rules are candidates. Pass-through: the CPU's bus lanes reach the register unchanged, so a doubleword keeps its
value and a narrower access reaches the register at address XOR (8 - size). Reversed: a byte address names the same
byte for both byte orders, so a wide register reads back byte-swapped (the [little-endian O2 design](o2-little-endian.md)
adopts this for the QEMU model; the model reverses because QEMU converts a big-endian region for a little-endian CPU,
an emulator convention and not evidence). The chips page (`devices/re/memory.md`, "CPU access widths and a
little-endian processor") argues pass-through from the processor's lane table and CRIME's byte-mask interface and rates
it inferred; the QEMU O2 pages (branch `o2-le-crime-rating-20261127`, QEMU `5df7ed0c7f5`, corrected in `02ad49efb4b`) rate
the model's reversal an approximation and the hardware rule unknown. So the HAL and the drivers do not assume one: at
start-up each does one `ld` of the CRIME ID and `crime::rule::init` takes the ID byte (family `0xa` on the specification; `0xb` is accepted too) in the low byte as pass-through and in
the top byte as reversed (the model reads `0xa1`, in the top byte). An ID that fits neither stops the HAL
with bug check `0x57494e43` carrying the value read (the drivers refuse to start).

| Access | `o2hw` primitive | Rule |
|---|---|---|
| 64-bit register: CRIME, MACE peripheral, PS/2, timers, Ethernet, I2C, audio | `read64`, `write64` | one aligned `ld`/`sd` through asm; swap the value when the detected rule is reversed |
| 32-bit register: MACE PCI bridge including CONFIG_ADDRESS and CONFIG_DATA, GBE | `read32`, `write32` | `lw`/`sw`; reversed: swap the word; pass-through: address XOR 4; callers pass and receive the logical value |
| Byte register: UARTs, DS1685, flash | `read8`, `write8` | `lb`/`sb`, unchanged (byte-invariant; observed in the QEMU spike) |
| PCI I/O and memory | the caller's own accesses | wide accesses swap as above; byte accesses follow the window's byte rule, one constant `PCI_BYTE_RULE` |
| Descriptor in RAM that a device reads: SCB, scatter list, tile list, Ethernet ring | `be32`, `be64` | fields are big-endian by byte address, so the driver stores them reversed; packet and sector bytes are plain |

Each remaining unknown is one named constant in `o2hw` (`PCI_BYTE_RULE`, `PCI_DMA_VIEW_BASE`, the GBE pixel order, the
byte position of the byte devices inside a doubleword), so a hardware answer changes one line. Stock drivers do their own
port reads and the HAL cannot swap them ([4.1](#4-1-scsi-stock-aic78xx-sys)).

The kernel's trap frame saves 64-bit general registers (observed: `sd` sequences in the exception entry), so an interrupt
between the halves of a `ld`/`sd` loses nothing and the HAL does not mask interrupts around MMIO. An uncached store that
must complete is followed by `sync` or a read of a register in the same chip.

### 3.2 Initialisation phases

| Step | Entry | What happens |
|---|---|---|
| Entry state | kernel start, interrupts off, IRQL HIGH | firmware has set Config.K0 to 3 and SE to 0, primary caches invalid, TLB initialised (software expectation: chips `prom-r5000.md`). The kernel copies K0 into every PTE it builds (observed) |
| Phase 0 | `HalInitSystem(0, LoaderBlock)` | list below |
| Per processor | `HalInitializeProcessor(0)` | empty, as in `halfxs.dll` (`0x800188f8` is `jr ra`) and the NEC HAL (observed) |
| Phase 1 | `HalInitSystem(1, ...)` | connect the clock, enable IM7, set up PCI bus handler state, enable the dispatchers for IP2..IP6, write the first `tick` line; `HalReportResourceUsage` reports CRIME, MACE, GBE, flash and PCI ranges |

Phase 0, in order:

1. Check `Prcb->MajorVersion == 1`, else bug-check `MISMATCHED_HAL` (`0x79`), as `halfxs.dll` does.
2. Find the configuration entries (display controller and monitor, system node) with `KeFindConfigurationEntry`; no
   display node means serial only. Read the OEM font pointer at `LoaderBlock + 0x50` and the configuration root at `+0x30`
   ([3.9](#3-9-display-for-boot-text)).
3. Write `KeNumberTbEntries` = 48 (64 when PRId implementation is 9, the R10000: the kernel flushes only that many entries, and `tlbwr` fills all 64) and `KeNumberProcessIds` = 256 (observed in `halfxs`; the R5000 has 48 entries and an
   8-bit ASID). The kernel wires five entries itself; 3 and 4 are free and unused.
4. Fill the PCR interrupt tables ([3.3](#3-3-pcr-fields-the-hal-owns)).
5. Install the data and instruction bus-error routines and, with `KeSetCacheErrorRoutine`, a cache-error routine that logs
   `CacheErr` and bug-checks.
6. Read the CRIME ID and revision, which selects the error register offsets.
7. Read the Count rate from the firmware's private vector 12 and fill `StallScaleFactor` from it ([3.5](#3-5-clock-profile-timer-and-stall)). A firmware that reports none bug-checks `0x57494e4b`.
   This is `HalInitSystem`, not `HalInitializeProcessor`, because `halfxs` stores it in its init path (`0xfffff4cc` at
   `0x80018420`, `0x800184c8`, `0x800186e0`; observed).
8. Fill `HalDispatchTable` (version 1) and call `KeSetTimeIncrement(100000, 10000)` (observed in `halfxs`).
9. Initialise the display. The HAL prints no banner of its own: the boot checks read `RESOURCEMAP\Hardware Abstraction Layer\Windo2 HAL (IP32)`
   from the guest's registry export.

### 3.3 PCR fields the HAL owns

Observed in the DDK `KPCR` and the kernel and HAL readings (`nt4-mips-requirements.md` 5.3).

| Field | Offset | windo2 value |
|---|---|---|
| `InterruptRoutine[256]` | `0x004` | slots 3..7 per line; `0x20 + n` for CRIME bit n; `0x40 + n` for MACE ISA bit n; 0..2 are the kernel's |
| `IrqlMask[32]` | `0x4e0` | Cause high nibble (IP7..IP4) and low nibble (IP3..IP0 plus 16), highest set bit wins |
| `IrqlTable[9]` | `0x500` | Status IM mask per IRQL: `ff fe fc f8 f0 c0 80 00 00` |
| `DataBusError`, `InstructionBusError` | `0x4d4`, `0x4d8` | routines that decode the CRIME error registers and bug-check |
| `StallScaleFactor` | `0x4cc` | from the firmware's Count rate |
| `HalReserved[16]` | `0x560` | per-processor HAL state (CRIME mask shadow, flags) |

The kernel owns cache sizes, K0 policy, PRId and page-colour fields; the HAL only reads them.

**CRIME error registers.** CPU error address is at `0x40`. CPU error status is at `0x48` on CRIME 1.1 and `0x1048` on
CRIME 1.5 (Table 5-7: established). The memory error status (`0x250`) and address (`0x258`) are also decoded and cleared
on a bus error (software expectation: chips CRIME page). The offset is keyed on the revision read in phase 0. CRIME is on
the system board; the R5000 O2 is expected to carry 1.1 (the model's `legacy-software` profile), unknown.

### 3.4 Interrupt routing

The kernel dispatches on Cause bits and has no hook for external masking (observed), so IRQL is a property of the CPU
line. The map must not decrease with the line number, because the kernel takes the highest pending line (inferred; the NEC
tables are monotone).

| Cause line | IRQL | Use |
|---|---|---|
| IP0, IP1 | 1 APC, 2 DPC | software, the kernel's |
| IP2 | 3 | CRIME group A |
| IP3 | 4 | CRIME group B |
| IP4, IP5 | 5 | CRIME software 0 (unused); audio, software 1 |
| IP6 | 6 | CRIME error causes |
| IP7 | 7 | CPU Count/Compare, the system clock (NEC Table 10-1: established; the IRQL is a choice); level 8 (profile) is unused at first |

**The map is always the grouped one.** CRIME 1.5 Table 5-5 groups its 32 causes onto IP2..IP6 (established, for the
R10000). What an R5000 board wires is unknown; Linux chains all of CRIME from IP2 (software expectation). The HAL reports
the grouped IRQL for every source and has no switch. A source that arrives on a lower line than reported is masked
whenever its reported line is (`IrqlTable` masks lower lines when a higher one is masked), so the error is safe; reporting
low and arriving high, the unsafe direction, cannot happen. One demultiplexer serves IP2..IP6: it reads CRIME interrupt
status (`0xB4000010`), masks it with the HAL's enable shadow, and services set bits in a fixed order, errors first.

**Count/Compare reaches IP7 only if boot-mode bit 11 (`TmrIntEn`) is clear**, and the `Int*[5]` pin is ORed in (NEC VR5000
manual; `o2-feasibility.md`). Whether the O2 module leaves it clear is unknown. Failure signature: the banner prints and
no `tick` line follows. Bring-up fallback: MACE compare timer 1 through CRIME group A at IRQL 3, too low for a real clock
and enough to continue.

**Entry convention.** The kernel selects the IRQL from Cause and calls `InterruptRoutine[irql]`, first switching to an
interrupt stack for IRQL 3 and above (observed: requirements note, `0xb0978` and `0xa66f4`). Which registers carry the
trap frame, what the handler may clobber and how the stack is left are not in the DDK. They are read from the line
handlers in `halfxs.dll` and the kernel dispatch code. The handlers are
`global_asm!` stubs that pass the trap frame to Rust.

**Every source.** Vectors are `0x20 + CRIME bit` and `0x40 + ISA bit` (established: CRIME Table 5-5, MACE Table 90, ISA
status layout MACE p.125). CRIME bits 4, 5 and 6 are groups of ISA bits.

| Source | CRIME bit | ISA bit | Vector | IRQL | Used |
|---|---|---|---|---|---|
| CPU Count/Compare | n/a | n/a | clock routine | 7 | yes |
| AIC-7880 SCSI 0, 1 | 8, 9 | n/a | `0x28`, `0x29` | 4 | yes |
| PCI slots 0..2 INTA, shared inputs | 10..15 | n/a | `0x2a`..`0x2f` | 4 | no card |
| MACE Ethernet; serial/parallel group | 3; 4 | n/a; 16..31 | `0x23`; `0x40 + bit` | 3 | later |
| Misc group: RTC; PS/2 keyboard, mouse; compare timers | 5 | 8; 9, 11; 13..15 | `0x48`; `0x49`, `0x4b`; `0x4d`..`0x4f` | 3 | PS/2 only |
| Audio group | 6 | 0..7 | `0x40`..`0x47` | 5 | no |
| GBE 0..3 | 16..19 | n/a | `0x30`..`0x33` | 4 | if the miniport asks |
| CPU interface error, memory error | 20, 21 | n/a | `0x34`, `0x35` | 6 | log and bug-check |
| MACE PCI error; CPU sys corrected error | 7; 30 | n/a | `0x27`; `0x3e` | 6 | masked during probes; log |
| VICE, renderer, video in/out, soft | 31, 22..29, 0..2 | n/a | none | n/a | left masked |

`HalEnableSystemInterrupt(Vector, Irql, Mode)` sets the CRIME enable bit (`0xB4000018`) and, for ISA children, the ISA
mask bit (`0xBF310018`). Level MACE sources are cleared in the device; GBE edge causes by writing 0 to the bit in the
CRIME hard interrupt register (software expectation: chips CRIME page). Masking one CRIME source by IRQL is not possible,
as on every MIPS HAL.

**Absent devices.** A configuration read of an empty slot returns all ones and raises the MACE PCI error cause (bit 7) and
a bridge flag; the chips pages show SGI's software testing CRIME hard interrupt bits 21, 20 and 7 after each probe and
clearing the flags (software expectation). The HAL keeps bit 7 masked, clears the flags around each probe, and unmasks it
after enumeration.

### 3.5 Clock, profile timer and stall

| Item | Design |
|---|---|
| System clock | Count/Compare on IP7, 10 ms (increment 100000 in 100 ns units; range 1 to 10 ms). The ISR advances Compare by the interval (the write clears IP7), re-arms if Count already passed it, and calls `KeUpdateSystemTime(TrapFrame, increment)`. The kernel zeroes Count and Compare at start and leaves the source to the HAL (observed) |
| Count rate | half the pipeline clock by default (software expectation: chips `prom-r5000.md`; about 100.25 MHz on a 200 MHz part in a public boot report). The HAL measures nothing: it calls ARC private vector 12 through the system parameter block, which returns the CPU clock in whole MHz (twice the Count rate) as the stock PROM measured and rounded it (chips `platforms/ip32/prom-firmware-env.md`, "Clock-rate vector"), so the HAL, the ARC layer and the firmware agree on one value |
| `KeQueryPerformanceCounter` | 64-bit sum of Count wraps accumulated in the clock ISR plus current Count; frequency is the measured rate |
| `KeStallExecutionProcessor` | busy-wait on Count at the measured rate; `StallScaleFactor` is filled from the same rate |
| Profile | `ProfileTime` runs from Count/Compare: `HalStartProfileInterrupt` arms Compare at the interval `HalSetProfileInterval` set (100 ns units, floor 100 us, default 1 ms) and the clock ISR hands each tick to `KeProfileInterrupt`; the other sources are CPU event counters and are not driven. The MACE timers are level-sensitive through CRIME group A, too low for the clock (MACE 7.1), so they are not used. Host-tested; `origin200-profile` is the Origin 200's guest check and the O2 has none |

### 3.6 R5000 cache routines

The kernel has no cache instructions; all maintenance is HAL code. The R5000 has separate 32 KiB, two-way, 32-byte-line
primary caches (the way is address bit 14, the set bits 13:5) and an optional direct-mapped secondary cache that Config.SE
enables (VR5000 manual, chips `r5000/README.md`). **Decision: run with the secondary cache disabled.** The firmware leaves
SE clear and the configuration tree reports none, so the HAL never enables it. The routines do look at Config: when SE is set and the size
code says a cache is there, an index sweep also page-invalidates the secondary and a page flush invalidates its page (the code Linux's
`sc-r5k.c` uses), and an R10000 module's two-way secondary is swept with its own way bit. That is host-tested against a recording backend and has not run
with a secondary cache. Operation codes are in the VR5000 manual's CACHE table (`0x00`, `0x01`, `0x0d`, `0x10`, `0x11` and `0x15` are the
ones used).

| Export | What it does |
|---|---|
| `HalSweepDcache`, `HalSweepIcache` and `...Range` | one pass over 32 KiB of KSEG0 in 32-byte steps with the index operation; the way is address bit 14, so one pass covers both ways (do not copy the NEC "second way is bit 0" code); Status forced to `0x20000000` while looping |
| `HalFlushDcachePage`, `HalPurgeDcachePage`, `HalPurgeIcachePage`, `HalChangeColorPage` | hit operations through a temporary TLB entry at the current Wired index with the colour-matched virtual address (a hit operation indexes by virtual bits), Wired raised past it while it is used so a refill cannot evict it; same method as the NEC HAL |
| `HalZeroPage`, `KeFlushWriteBuffer` | map as above, `cache 0x0d` per line, then stores; `sync` |

The machine has no I/O coherence (established: CRIME spec; Linux marks it non-coherent), so the kernel's flush calls
matter and `KeSetDmaIoCoherency` is not called.

| Call | Cache work |
|---|---|
| `HalFlushIoBuffers`, called by `IoMapTransfer` and `IoFlushAdapterBuffers` at the start and end of a transfer | device to memory: writeback-invalidate the buffer lines so no dirty line lands over the data; memory to device: writeback; instruction page: purge I; whole-cache path above a size threshold |
| `HalAllocateCommonBuffer`, `HalFreeCommonBuffer`, `HalFlushCommonBuffer` | uncached pages from `MmAllocateNonCachedMemory`; the flush is a no-op |
| `HalGetDmaAlignmentRequirement` | the D-cache line size, 32 |

QEMU is coherent, so a missing flush passes every emulated test. The defence is a host test per call against a recording
`o2hw` backend that asserts the cache operations issued (milestone 1), and hardware later. No R5000 errata publication was
found (chips R5000 page).

### 3.7 DMA on a non-coherent machine

MACE accepts PCI bus-master addresses in the low 2 GiB: `0x00000000-0x3fffffff` and `0x40000000-0x7fffffff` are two views
of the same RAM offset, one byte-swapped and one native for sub-64-bit transfers (established: MACE pp.157-160, CRIME
pp.47-52). A page in the low 256 MiB has a CPU physical address equal to its RAM offset; one above it is at `0x40000000` plus the
offset, so the HAL takes the offset from either (`bus::ram_offset`) and the PCI address is `offset + view`, which reaches all 1 GiB. A little-endian CPU and a little-endian PCI device agree on byte addresses, so the view that preserves
them is right. The spec calls it the native view at `0x40000000`; the QEMU model reverses the two roles, an approximation
in its MACE page. `PCI_DMA_VIEW_BASE` is the one constant. Measured on the model (stock aic78xx.sys, notebook entry of 2026-11-23): the
`0x40000000` view reverses the bytes of byte accesses, so the sequencer's in-queue byte read back as the wrong one,
while view 0 keeps them, and the constant is 0. On hardware it is unknown.

`HalGetAdapter(DeviceDescription)`: a 32-bit scatter/gather bus master (the AIC-7880 through `scsiport`) gets
`IoMapTransfer` returning, per contiguous physical run, `physical + view` and the length. Hardware has no map registers,
so the reported count is bookkeeping and `HalAllocateAdapterChannel` calls the driver's routine at once. Any other master
and all slave DMA return NULL; nothing in the first stages asks. Common buffers are uncached, contiguous, below 256 MiB (KSEG1 reaches no more),
logical address physical plus view. Unknown: that the kernel flushes cached lines before the first uncached use; the smoke
driver tests it with a pattern.

### 3.8 Bus address translation and PCI

`HalTranslateBusAddress(InterfaceType, BusNumber, BusAddress, &AddressSpace, &Translated)`:

| Interface | Space in | Result |
|---|---|---|
| Internal | memory | physical = bus address (CRIME, MACE, GBE blocks); our drivers use it |
| PCIBus 0 | I/O | `0x18000000 + address` below 32 MiB, reported back as memory space (MIPS has no port space, so `ScsiPortReadPortUchar` is a plain load). The 4 GiB I/O window at `0x1_0000_0000` is not used |
| PCIBus 0 | memory | PCI memory is at `0x80000000` and up (below is host RAM, MACE 9.3.1): `0x2_0000_0000 + address`, the high window, which NT maps through its 36-bit PTE. The low alias `0x1a000000 + (address - 0x80000000)` is avoided: its span depends on the CRIME revision (16 MiB on one variant; `o2-mace-base.md`) |
| other | | not supported |

The firmware assigns BARs at `0x80000000` and up.

**Configuration.** MACE has one bridge, bus 0. `CONFIG_ADDRESS` is the standard mechanism-1 word (bus 23:16, device 15:11,
function 10:8, register 7:2); the bridge turns the device number into a one-hot select on `AD[17:11]`, device n on
`AD[11+n]` (MACE 9.3.3, chips MACE page), so software never writes the one-hot word. Devices 7 to 31 have no `AD` bit and
master-abort, so the HAL answers "no device" for them without touching the bridge (`scsiport` scans all 32). Devices 1 and
2 are the SCSI controllers, 3 to 5 the slots. `HalGetBusData`, `HalSetBusData` and the `...ByOffset` forms use
`read32`/`write32` with software shifting for byte and halfword fields and read-merge-write for partial writes (software
expectation: chips MACE page); the status half of the command register is masked on write. Interrupt lines for
`HalGetInterruptVector(PCIBus, ...)` come from the table in 3.4, not the Interrupt Line register.

**`HalAssignSlotResources`** is on the milestone 5 path: `scsiport` calls it for both on-board controllers. It reads the
configuration header, takes the firmware's BARs as they are (an I/O BAR the PROM left at its all-ones probe, as it does on both controllers, is assigned from `0x1000` up; the firmware's cache line size `0x20` and latency `0x10` stay), and returns a resource list with a translated port range per
I/O BAR, a memory range per memory BAR and one interrupt (vector and IRQL from the table). It sets I/O, memory and
bus-master enable in the command register if the firmware left any off.

### 3.9 Display for boot text

`HalDisplayString` carries the boot banner and the blue screen and must not depend on any driver.

The shared console, the `Head` trait a GBE backend implements and the node-to-backend choice are in [the boot display design](hal-boot-display.md); the GBE head is `gbe::display` (8-bit colour index into the tiles; the HAL's `HalDisplayString` draws on it, observed on QEMU in the
[O2 notebook](../notebooks/windo2.md), 2026-11-25).

- **State and tiling.** The firmware leaves GBE running with the tile list in firmware-permanent memory, and the HAL reads
  mode, depth, tile list address and entry view from the display controller's configuration data
  ([6.2](#6-2-pinned-interface-contracts)); no node means serial only. Tiles are 64 KiB, 128 rows of 512 bytes, 512, 256 or
  128 pixels wide at 8, 16 or 32 bits; the normal-plane list holds 16-bit entries, each the upper half of a tile's address
  (established: GBE spec, `o2-gbe-scanout.md`). The HAL builds no list. It converts each entry to a physical address with
  the view the firmware declares, `(entry << 16) - view_base` with base 0 (low view) or `0x40000000` (full alias). CRIME
  1.5 gives GBE the full alias only, but public Linux and NetBSD program low values and the fitted CRIME revision is
  unknown (`o2-gbe-dma-addressing.md`), so the HAL assumes neither. One `tile_addr(x, y)` owns the geometry. It writes
  tile memory (below 256 MiB) through KSEG1, and in 8-bit modes the colour-map entries it uses, restoring nothing.
- **Font.** `HalpInitializeDisplay` in `halfxs.dll` (`0x80017904`, called from `HalInitSystem` phase 0) reads the OEM font
  pointer at `LoaderBlock + 0x50` and `ConfigurationRoot` at `+0x30`, then reads the pixel width and height at font
  `+0x56` and `+0x58` directly (observed). So `osloader` hands the HAL the in-memory FNT resource, not the `.FON` file,
  and the windo2 HAL parses the same structure. The font is the 8x16 `vgaoem.fon`; none ships with the HAL.
- **Pixel order.** Within one 256-bit fetch pixels are "big endian with the least significant word leftmost"; the byte
  order inside a 32-bit pixel is not fully stated (GBE spec p.13-14). Software expectation, not measured: the leftmost pixel at the lowest
  address, each pixel big-endian (crime `devices/gbe/gbe.md`, "Tile and pixel layout by depth" (2026-11-27)). Isolated in `tile_addr` and `put_pixel`; a hardware frame dump would
  measure it. The model fixes the same order and the code is tested against it.
- **Hand-over.** `HalAcquireDisplayOwnership` stores the video port's reset callback (`videoprt.sys` imports it;
  observed). On bug-check `HalDisplayString` calls it to return the miniport to the firmware's mode before drawing the
  blue screen.
- **Mirror.** The same text goes to MACE UART 1 (polled) in a debug build or with `console=d`; the kernel debug port
  routines use UART 1 directly and do not depend on HAL state.

### 3.10 Restart, halt and power-off

NT never calls the ARC vector after kernel start in the traced HAL, so restart is a hardware reset by the HAL (observed:
magnum trace).

| `HalReturnToFirmware` | Action |
|---|---|
| Restart, Reboot, interactive mode | flush the data cache, store the doubleword `0x800` alone to CRIME CPU interface control (`0xB4000008`), the cold reset (CRIME 1.5 Table 5-9: established; Linux and NetBSD restart the O2 this way: software expectation), and spin. The register is not read first: QEMU's model resets on exactly bit 11 and refuses bit 11 with any other bit, and whether a read-modify-write also resets on hardware is unknown. The store leaves the watchdog enable (bit 9) and the other writable control bits at 0, which a restart does not need | |
| What IRIX does instead | Writes the flash environment, clears the CRIME ECC enable (`0x14000200`), stops GBE and jumps to the PROM re-entry `0xbfc00100` with a0 = 5 (restart, halt) or 6 (reboot), with no CRIME reset (established, chips `platforms/ip32/restart-halt-and-power-off.md`). A HAL that jumped there did not come back on the rebuilt PROM: Setup's first restart never started the second boot, so the HAL keeps the CRIME reset. Whether the rebuilt PROM keeps that entry, and in what processor state, is unknown |
| Halt, power down | print the "safe to turn off" text and spin with interrupts off. The calendar clock has a power-off control that Linux's `ip32-reset.c` and its DS1685 driver use; the sequence is read from them when needed |


Table 5-9 marks the soft reset (bit 10) unused in 1.5; CRIME 1.1 had both, and whether bit 11 behaves the same there is
unknown. A cold reset restarts the firmware at the flash vector. NT's startup writes `0xbfc00300` to physical `0x400`, the
word the SGI warm hand-off tests, so a soft reset would not find its marker; windo2 always cold-resets.

### 3.11 Real-time clock, NVRAM and remaining exports

**Clock.** The DS1685 (chips `ds1685/README.md`) has registers at `0xBF3A0000 + 0x100 * n` in byte position 7, extended
registers in bank 1 and the century at `0x48` in bank 1. Read: wait out the update-in-progress flag, read, convert binary
or BCD and 12 or 24 hour from register B (the HAL reads the mode, never assumes it). Set: stop updates with SET, write,
clear SET; save and restore the bank bit. Software expectation from the Linux and OpenBSD drivers via chips.

**Environment.** NT's setup writes boot variables through the HAL, not the ARC vector (observed: magnum trace). The O2
store is the flash `env` segment at `0xBFC04000`: a 16-word header with a sum-to-zero checksum, `NAME=VALUE` strings, then
a body checksum, rewritten in 256-byte pages each verified by polling the last byte (chips `prom-environment.md`, with the
AT29C040A program sequence). The HAL reads the pool case-insensitively; to set a variable it rebuilds the pool, recomputes
both checksums (as big-endian words, the order the PROM reads) and programs the segment from RAM, never executing from
flash. The names NT writes (`LOADIDENTIFIER`, `OSLOADER`, `OSLOADPARTITION`, `OSLOADFILENAME`, `OSLOADOPTIONS`,
`SYSTEMPARTITION`, `COUNTDOWN`, `AUTOLOAD`, `FWSEARCHPATH`, `LASTKNOWNGOOD`) must survive and be read by the firmware.
The five IRIX also boots from (`OSLOADER`, `OSLOADPARTITION`, `OSLOADFILENAME`, `OSLOADOPTIONS`, `SYSTEMPARTITION`) are stored as
`nt_OSLoader` and so on, so NT leaves the user's alone.
Calling the firmware's `SetEnvironmentVariable` through the vector is rejected: the HAL would depend on firmware memory
the kernel has since changed. Unknown: flash write timing, settled by a write-and-reboot test.

**Remaining exports.** All 69 exist from the first build. `HalCallBios` and `HalMakeBeep` answer FALSE, `HalReadDmaCounter` returns 0 (the hardware has no
counter), and the multiprocessor exports are stubs; `HalAllocateCrashDumpRegisters` hands back the adapter itself as the dump path's base; the partition and drive-letter routines forward to the standard implementations
through `HalDispatchTable`; `KdPort*` use UART 1, polled, honouring `/BAUDRATE`.

## 4. Drivers, in install order

Text-mode setup needs the kernel, the HAL, one SCSI driver, the keyboard port and class drivers and a display miniport
(observed: requirements note 4.7). The GUI phase and the desktop add the mouse.

### 4.1 SCSI: stock `aic78xx.sys`

Observed in the shipped image: it imports only `scsiport.sys` functions, every register access is a byte through I/O space
(`ScsiPortRead/WritePortUchar`), and its device id list includes `0x8078`, the AIC-7880 the O2 presents. `scsiport.sys`
reaches the HAL through `HalGetAdapter`, `IoMapTransfer`, `IoFlushAdapterBuffers`, `IoFreeAdapterChannel`,
`IoFreeMapRegisters`, `HalAllocateCommonBuffer`, `HalFreeCommonBuffer`, `HalGetBusData`, `HalSetBusDataByOffset`,
`HalAssignSlotResources`, `HalTranslateBusAddress`, `HalGetInterruptVector` and `KeFlushWriteBuffer`, all covered in
section 3.

Setup does not find the driver by itself: the media's `[Map.SCSI]` has no `aic78xx` entry, only `[SCSI.Load]` and
`[SCSI]` (the manual "pick from list" route). The Setup CD asks for it by name ([5.2](#5-2-the-setup-cd)).

It works: every boot check reads its disk through it ([O2 status](../status/ip32-o2.md)). Two hardware questions remain open
(section 8): the byte rule for PCI I/O, since the driver's own loads reach a register at `base + offset` and the HAL cannot
swap them, and the bus-master view (3.7). The model's byte rule is inherited from the big-endian machine as an approximation.
A new Rust miniport on the same `scsiport` interface, with `o2hw` doing the compensation, is built only if hardware proves the stock driver cannot work.

### 4.2 Keyboard and mouse: new port driver

`i8042prt.sys` reads and writes the 8042's ports with `READ_PORT_UCHAR` and parses 8042 command sequences (observed:
imports). MACE's PS/2 block is a different device: two 64-bit register sets at `0x320000` and `0x320020`, each with
transmit at `+0` (write-only), receive data at `+8`, control at `+0x10` and status at `+0x18` (offsets: MACE Table 70,
established). Control bit 1 is transmit enable, bit 3 receive interrupt enable and bit 4 clock inhibit, which resets to 1;
status bit 4 is receive full and bit 6 parity error. No 8042 sits in between, so stock `i8042prt` cannot work.

One driver serves both ports and exports what `kbdclass` and `mouclass` expect (the `IOCTL_INTERNAL_*_CONNECT` calls and
callbacks), with a byte state machine per port (reset and enable, self-test and acknowledge, retry on resend) and
interrupts on ISA bits 9 and 11, CRIME bit 5. NT's keyboard class expects XT (set 1) codes, which the 8042 produced by
translating set 2; the keyboard talks set 2, so the driver translates, table-driven, with `E0` and `E1` prefixes. Mouse:
three-byte packets, wheel mode optional. The stock class drivers stay. Setup's text mode loads `i8042prt.sys` whatever the machine has, so the Setup CD carries this driver under that name ([`tools/ntsetup`](../../tools/ntsetup/README.md)).

### 4.3 Display

**Superseded: a GBE miniport that offers the firmware's one 8-bit mode under stock `framebuf.dll`.** `crime.sys` and `crime.dll` replaced it. The miniport programs twelve modes (640x480 to 1280x1024, each at 8, 16 and 32 bits) and the display driver draws into the tiles, using CRIME's drawing engine for fills and copies ([`drivers/crime/README.md`](../../drivers/crime/README.md), [O2 status](../status/ip32-o2.md)). Old text: `git show 9299e33b:docs/designs/windo2-nt-platform.md`.

**Stock `framebuf.dll` in Setup.** `TXTSETUP.SIF` lists `framebuf.dll` in `[files.vga]` (always copied), and the
`[Display]` entries `g300` and `g364` name only a miniport, so Setup uses it. The shipped `FRAMEBUF.DLL` (machine `0x166`)
imports only `WIN32K.SYS` and matches the DDK sample under `src/video/displays/framebuf`: no drawing hooks, it draws into
the mapped linear buffer at 8, 16, 24 and 32 bpp and declines pointer shapes so the engine draws a software cursor
(observed). It needs a linear frame buffer, which the shadow below provides.

**Shadow buffer.** The engine draws into mapped video memory with a linear stride and GBE needs 64 KiB tiles; the two
coincide only for a 512-pixel-wide 8-bit mode. So the miniport presents a linear shadow and a refresher copies it into the
tiles.

- *Where it comes from.* The firmware reserves a contiguous 3 MiB region (1024x768x32) below 256 MiB, marks it
  firmware-permanent so NT never uses it as RAM, and names it in the display configuration data. A miniport cannot
  allocate RAM through `videoprt` (VIDEO.H offers `VideoPortMapMemory` for device ranges and no allocator), so the region
  is reported as a device access range.
- *Mapping.* `videoprt` maps it uncached through `MmMapIoSpace` for the engine, as for any video memory. The refresher
  reads it through the same uncached attribute (KSEG1, physical below 256 MiB), never a cached KSEG0 alias, so it cannot
  see stale lines. It never writes the shadow, and writes tiles through KSEG1.
- *Refresh.* Stock `framebuf.dll` reports no dirty regions, so the refresher keeps a private copy in pool memory, compares
  the shadow against it in bands of 16 scan lines and copies only changed bands to the tiles. A 33 ms DPC timer scans up to 16
  bands from a wrapping cursor and stops after pushing four ([`drivers/crime`](../../drivers/crime/README.md)). The cost on
  hardware is unknown.

### 4.4 Serial and Ethernet

Neither is needed to install or reach the desktop. Ethernet is built: `macenet.sys`, an NDIS 3.0 miniport over `mace-eth`
with `be64` descriptors, passed the ping check on a Jazz-made disk (2026-11-27); no answer set installs it yet, so `o2-net` is refused ([crates/mace-eth](../../crates/mace-eth/README.md), [O2 status](../status/ip32-o2.md)). The MACE Ethernet block is a 64-bit
register set with DMA rings, not a PCI NIC (chips MACE page); the station address comes from the network controller's configuration data (observed: magnum trace, the SONIC node). The payload
byte order is unknown.

Serial is built as `maceser.sys`, under its own service beside stock `Serial`, for the second UART (COM1); the first stays the HAL's console. Stock `serial.sys`
reads registers 0 to 7 at a compile-time stride of 1 (STOP 0x2E at the third register in the 2026-11-25 Setup run), and the MACE UARTs have one register per 256
bytes. `ip32/setup` installs it from `cmdlines.txt`, and `o2-serial` passed three of three on 2026-12-10 (a guest run on an earlier tree).

## 5. Install path

### 5.1 What the loaders do

`setupldr` picks the HAL by matching the ARC system identifier against `TXTSETUP.SIF` `[Map.Computer]` (exact,
case-insensitive, or a leading `*` for substring) and matches the SCSI adapter, display, keyboard and pointer identifiers
against `[Map.SCSI]`, `[Map.Display]`, `[Map.Keyboard]` and `[Map.Mouse]` the same way (requirements note 4.3 and 4.7).
The installed system loads `hal.dll`, the name setup copies the chosen HAL under. The firmware keeps SGI's root identifier
`SGI-IP32`, which matches no stock entry.

### 5.2 The Setup CD

The CD is made from the owner's own NT 4.0 MIPS ISO at build time; nothing Microsoft is committed or redistributed and the output goes to ignored storage.

**Superseded: patching `TXTSETUP.SIF` with `[Map.Computer]`, `[Map.SCSI]`, `[Map.Display]`, `[Map.Keyboard]` and `[Map.Mouse]` entries for our identifiers.** [`tools/ntsetup`](../../tools/ntsetup/README.md) replaced it: an answer file and OEM set make text mode load `windo2.dll` as an OEM HAL, stock `aic78xx.sys` is asked for by name, `crime.sys` stands in as `jazzg364.sys` for the loader, with the OEM display entry `crime.sys` and `crime.dll` for the installed system, and `macekbd.sys` stands in as `i8042prt.sys`. Old text: `git show 9299e33b:docs/designs/windo2-nt-platform.md`.

There is no OEM floppy: `SETUPDD.SYS` has floppy device strings and `FLOPPY.SYS` drives an ISA controller the O2 lacks (the code path was not
traced). A diskette route is a later, optional extra.

### 5.3 The sequence

From the firmware command monitor, `arcinst` from the CD's `mips` directory creates the 6 MB FAT system partition, then
`setupldr` from the same directory starts setup (both through `boot -f`). Text-mode setup shows the licence, then a
hardware summary that lists our computer, display, keyboard and pointer entries without prompting (inferred), finds the
SCSI adapter, and takes the partition, format and file copy. At its end it writes the boot variables through the HAL
(flash pool) and restarts, and the HAL cold-resets. The firmware's autoboot builds `argv` from the variables and runs the
OS loader from the FAT partition; GUI setup (name, key, computer name, no network) then restarts to the desktop.

### 5.4 Builder

**Superseded: `nt` subcommands (`build`, `cd-patch`, `disk`, `run`, `install-test`) added to `<run-tool>`.** The shoji repository has no `<run-tool>`; `tools/bootcheck/boot CHECK` starts the emulator and drives the guest, and `tools/ntsetup` and `tools/ntdisk` make the CD and disk ([bootcheck README](../../tools/bootcheck/README.md)). Old text: `git show 9299e33b:docs/designs/windo2-nt-platform.md`.

### 5.5 Driving and checking the guest

The magnum spike drove NT with QMP `sendkey` and `screendump`; so does this. Two readers:

- **Text mode** (setup's text phase, the blue screen): the OEM font is known and cells are 8x16, so a screen dump decodes
  to characters by matching cells against the font, and tests assert on text.
- **GUI** (GUI setup, the desktop): GDI text uses fonts such as MS Sans Serif, not the OEM font, so there is no cell decoding.
  Tests assert on hashes of fixed crops of known screens, taken once from a passing run and kept as goldens ([bootcheck](../../tools/bootcheck/README.md)),
  and on a small test application that fills known rectangles with known colours and changes one when clicked. It starts from the installed
  system's `Run` key, set up by an `$OEM$` command file on the Setup CD (the standard unattended-setup mechanism; inferred, not checked on MIPS media).

UART 1 carries `tick` lines in a debug build; UART 2 carries lines from a smoke driver started at boot
that exercises DMA alignment, uncached allocation and an exception under structured handling.

### 5.6 Development loops

Setup runs only for the setup milestones (4, 5 and 7). Day-to-day
development runs on four loops that need no setup:

1. **Host directory as a FAT partition.** A host directory is served as a read-only FAT system partition through QEMU's
   vvfat driver. The firmware's `OSLoadPartition` and `SystemPartition` point at it, and it holds `osloader`, `hal.dll`
   and the boot drivers, so a rebuilt HAL needs only a guest reboot. That NT's osloader reads from vvfat is inferred
   until tested. Read-only, because vvfat writes are fragile.
2. **Offline patching.** The powered-off disk gets files with mtools, in a container, and each experiment its own overlay, so
   reverting is deleting the overlay. No registry is edited offline any more: an INF does that in Setup. `tools/ntsetup/devrefresh` does the file swap for a
   Setup-made disk and marks the disk unrecorded.
3. **Skipping setup (retired).** Every check now boots a disk Setup made. The NT 4.0 MIPS install from the magnum spike
   ([trace note](../research/spike-magnum-arc-trace.md)) is cloned: its system and boot trees are copied,
   our HAL and drivers are swapped in, and the registry is fixed offline, so NT boots on the O2 without setup. The
   spike's disk is in local scratch, so it is copied to durable storage before this loop depends on it. That the
   registry fix is enough to boot the cloned tree is inferred.
4. **Debugging.** NT's kernel debugger runs over serial, with `/DEBUG /DEBUGPORT=COM1` in `OSLOADOPTIONS` (software
   expectation: an NT boot option, not yet run on MIPS). QEMU's gdbstub covers the earlier stages; the spike used it to
   trace the ARC calls (observed).

## 6. What this layer needs from its neighbours

### 6.1 By milestone

| Need | From: F firmware, Q QEMU's O2 model | First needed (milestone) |
|---|---|---|
| Start at the flash vector little-endian with K0 = 3, SE clear, caches invalid, TLB initialised, interrupts quiet (CRIME enable, MACE ISA mask, RTC enables zero; DMA and watchdog off); System Parameter Block at `0x1000`, vector length at least `0x8c`, the call set of [arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md) section 3 with ARC numbers, console ids 0 and 1 open | F | 2 |
| RAM described from page 0 up to 256 MiB, then the rest as one free block at page `0x50000`, sized from CRIME's bank controls; a free block for the loader at 6 MiB, page 0 and the SPB reserved, tile list and shadow region firmware-permanent; configuration tree with ARC numbering and the strings in 6.2, FPU and both primary caches, no secondary cache; `GetTime` read from the DS1685 with a full year | F | 2 |
| `partition(0)` is the whole MBR disk; byte-granular `Read` and `Seek`; `cdrom(n)fdisk(0)` with 2048-byte sectors; FAT and ISO 9660 readers; run `osloader` and `setupldr` as little-endian ECOFF at their link address; GBE running at 640x480 or larger with the declared tile list; console with 8-bit CSI, SGR colours 30-37 and 40-47 and `0x9b` function keys | F | 2, 4 |
| PCI: BARs at `0x80000000` and up, I/O, memory and bus master enabled on both SCSI controllers, line size and latency set, no error left pending | F | 5 |
| Flash `env` format unchanged, NT's names accepted, `argv` and `envp` built from them; leave physical `0x400` alone; accept a cold reset | F | 5, 6 |
| A little-endian CPU and an R5000 admitted, landed with a manual page; byte order as in the [little-endian design](o2-little-endian.md); 64 to 256 MiB of RAM; R5000 `CACHE` operations of 3.6 (may do nothing, must not fault), writable Config.SE; TLB and PTE behaviour for NT's refill code (48 entries, EntryLo reserved bits, 64-bit loads and stores in 32-bit kernel mode, `LLAddr`) | Q | 2 |
| Grouped interrupt wiring per Table 5-5, software interrupt register, hard-interrupt edge clearing, CRIME ID and revision, error registers per revision including the memory error registers; Count, Compare, the CRIME timer and the MACE UST from one clock with Count at half the CPU rate, and Count/Compare reaching IP7 only with mode bit 11 clear so the 3.4 failure can be reproduced | Q | 3 |
| DS1685 with banks, modes and update-in-progress; flash `env` programming with the AT29C040A sector sequence | Q | 3, 6 |
| GBE tile list with the declared view, tile layout, 8-bit palette and RGB8, a written-down pixel order, `screendump`; MACE PS/2 with scan code set 2 fed by `sendkey` and mouse events | Q | 4 |
| PCI low I/O window with a stated byte rule, the high memory window, a disk and a CD at once on the AIC-7880 controllers with working sequencer execution; CRIME control bit 11 resets into the flash vector | Q | 5 |

### 6.2 Pinned interface contracts

Shared with the firmware design. The strings are placeholders until the owner names them; the Setup CD and
the firmware must use the same ones. Node types are the ARC 1.2 names and numbers of
[arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md) section 4.1. The firmware's divergences from SGI's tree
are these strings, the ARC numbering, the display configuration data, the 256 MiB descriptors, SGR colour, the FAT and ISO
readers and byte-granular I/O; `hinv` and the rest of the stock tree are otherwise unchanged.

| Node | Class, type | Identifier | Matched by |
|---|---|---|---|
| System | System | `SGI-IP32` (SGI's own) | `[Map.Computer]` exact |
| SCSI adapter, two | Adapter, ScsiAdapter | `AIC-7880` | `[Map.SCSI]`: `aic78xx = *AIC-7880` |
| Display controller | Controller, DisplayController | `SGI-CRM, Rev B/C` (SGI's own) | `[Map.Display]`: `*SGI-CRM` |
| Keyboard | KeyboardPeripheral under a KeyboardController | `MACE-PS2-KEYBOARD` | `[Map.Keyboard]` |
| Pointer | PointerPeripheral under a PointerController | `MACE-PS2-MOUSE` | `[Map.Mouse]` |
| CD-ROM | `scsi(n)cdrom(m)fdisk(0)`: CDROM controller with a FloppyDiskPeripheral | as SGI's | `setupldr`'s path form (observed: magnum trace) |

The stock `PCAT_ENHANCED` and `PS2 MOUSE` identifiers must not be used, or setup would load `i8042prt`. Which side of each
`[Map.*]` line is the key is read from the shipped entries (`STANDARD = PCAT_ENHANCED`, `ps2 = "PS2 MOUSE"` show the key
first) when the builder is written.

**Display controller configuration data**, found with `KeFindConfigurationEntry`: a device-specific block of little-endian
32-bit words in the tree (plain memory, not MMIO).

| Offset | Field |
|---|---|
| `0x00` | version, 1 |
| `0x04`, `0x08` | width, height in pixels |
| `0x0c` | bits per pixel: 8, 16 or 32 |
| `0x10` | physical address of the normal-plane tile list (16-bit big-endian entries) |
| `0x14` | entry view: 0 = entries are `physical >> 16`; 1 = `(0x40000000 + physical) >> 16` |
| `0x18`, `0x1c` | physical base and size in bytes of the shadow region; base 0 if none |

## 7. Milestones and acceptance tests

Each stage names a test that decides it; none is done on a build alone. Every guest test has a wall-clock cap set from its
first measured run (three times the measured time); the starting placeholders are 30 minutes for milestone 4, 90 for 5 and
3 hours for 8, **approximations** until measured. A timeout is inconclusive until rerun with headroom, not a failure.

| # | Name | Content | Acceptance | Loop (5.6) |
|---|---|---|---|---|
| 1 | Image shape | HAL image builds with `.pdata`; 69 exports; host unit tests of pure logic (interrupt tables, BCD, tile addressing, scancode table, env checksum, flash page writer) and of each cache-touching call against the recording `o2hw` backend | a script compares the export list with `halfxs.dll`'s, checks every import resolves against the kernel's exports and the PE flags the loader needs, and checks that regenerated `.pdata` for `halfxs.dll` and `halr98b.dll` equals the shipped section. The smoke driver loads on magnum as a demand-start driver (as in the spike) and as a boot-start driver through `osloader` (new; reported separately). Its forced-exception test covers driver `.pdata` under the Jazz HAL, not windo2's | host tests; loop 2 for the magnum smoke driver |
| 2 | Banner | the firmware reaches the OS loader on the little-endian O2; the kernel loads the HAL from the magnum-installed disk, `HAL=` in `OSLOADOPTIONS` naming our file | UART 1 holds one banner line with CRIME and MACE revisions and the measured Count rate; no bug check before the missing-boot-device one | loops 3 and 1 (HAL on the system partition, `HAL=` in `OSLOADOPTIONS`) |
| 3 | Clock and interrupts | clock ISR, dispatch tables, CRIME demultiplexer, the entry-convention note | the boot reaches bug check `0x7B` (kernel and HAL phase 1 completed), shown through `HalDisplayString` on the GBE dump and UART; the banner's Count rate is within 1 percent of the model's configured rate, and `tick` lines on UART 1 number 100 per DS1685 second within 1 tick | loops 3, 1 and 4 |
| 4 | Text setup screen | GBE miniport with shadow and refresher; keyboard port driver | from the Setup CD, text setup's hardware summary decodes to our computer, display, keyboard and pointer entries; a scripted keystroke sequence advances past the licence; the refresher's pass time is recorded | setup from the Setup CD |
| 5 | Disk | stock `aic78xx.sys` with a disk and a CD at once; `HalAssignSlotResources` | the partition screen lists the disk size; setup formats, copies files and restarts; the HAL's cold reset returns to the firmware menu | setup from the Setup CD |
| 6 | Installed boot | boot variables written by the HAL; firmware autoboot | after the restart the firmware's `printenv` shows the variables the HAL wrote, the loader runs, and the kernel reaches GUI setup's first window (a golden crop hash) with no HAL bug check | loops 1 and 2 on the disk milestone 5 produces |
| 7 | GUI setup | stock `framebuf.dll` on the miniport, mouse | a golden crop hash for each wizard page; a mouse click advances one; setup completes and reboots | setup from the Setup CD |
| 8 | Desktop | logon, desktop, shutdown, restart | the test application's rectangles read back at the expected colours at 8, 16 and 32 bpp and a click changes one; the taskbar and open Start menu match goldens; Restart returns through the firmware and the desktop comes back; the smoke driver prints its pass line | loops 1, 2 and 4 on the disk milestone 5 produces |

**One test per unknown**, each written to fail if the policy is wrong rather than the model: the PCI byte rule (a pattern
through the bridge model, read at every width), the DMA view (a bus-master write seen from the CPU), the GBE pixel order
(a four-colour 2x2-tile image against the expected scan) and the CRIME error offset (read the revision, then force a bus
error). They pass in QEMU by construction; the owner runs the same tests on hardware.

**Later**, each needing its own plan: installing the Ethernet miniport from an answer set, a
hardware cursor and DID overlays, secondary cache enable, a diskette
route for OEM drivers, and trials on the owner's O2 (each needs the owner's agreement and a proposal).

## 8. Risks and unknowns

| # | Item | Rating | Effect | What settles it |
|---|---|---|---|---|
| 1 | What CRIME and MACE do for a little-endian CPU (pass-through inferred on the chips page; reversal is the model's approximation) | unknown, read at run time by `crime::rule::init` | every `o2hw` swap; whether stock drivers work | a hardware read of the CRIME ID: low byte `0xa1`/`0xb1` is pass-through, top byte is reversed |
| 2 | The PCI byte rule and DMA view for a little-endian CPU and device | unknown | whether the stock AIC driver works on hardware; Ethernet rings | the model's written rule, then hardware |
| 3 | Count/Compare reaches IP7 only with mode bit 11 clear; the CRIME revision on the R5000 board (error offsets, bit 11 reset, line map) | unknown | no clock; bus-error decode; restart; IRQL order | the module's mode stream, a CRIME ID read |
| 4 | NT's generic R4000 path on the R5000 (EntryLo reserved bits, `LLAddr`, 64-bit operations in 32-bit mode) | unknown | early crash | first boot on a model that enforces it |
| 5 | What `setupdd.sys` needs beyond kernel, HAL display, keyboard and disk | settled in QEMU: `o2-setup` completes with these drivers ([O2 status](../status/ip32-o2.md)); hardware unknown | extra driver or HAL export | a Setup run on hardware |
| 6 | GBE pixel order; shadow pass cost | pixel order a software expectation (not measured); pass cost unknown | wrong colours; slow screen | frame dump; the milestone 4 measurement |
| 7 | `TXTSETUP.SIF` grammar and the other files that name files | settled in QEMU: `o2-setup` installs from the CD `tools/ntsetup` makes | Setup does not install | a Setup run on hardware |
| 8 | QEMU is coherent; the secondary cache is left off by the HAL (its maintenance code is host-tested only) | limitation; choice | a missing flush is invisible | recording-backend tests; hardware |

## 9. Sources

The [plan](../plan.md); the notes in `docs/research/` (`nt4-mips-requirements`,
`halr98b-reading`, `o2-feasibility`, `arcs-vs-nt-arc`, the spikes); chips `815f5956` and its copies of the CRIME 1.5
(Tables 5-5, 5-7, 5-9), MACE 2.0 (9.3, Tables 70 and 90) and GBE 1.1 specifications; Linux `ip32-reset.c` (linux-mips
`c9bace5bce3e`); NEC VR5000 manual U11761EJ6V0UM; the NT 4.0 DDK (Jan 1997); and the build 1381 MIPS binaries named in the text.

Exposure: no IRIX source, leaked Windows source, Windows Research Kernel or restricted software store was read. The CRIME,
MACE and GBE specifications were read only at the passages cited; the MACE and GBE files embed vendor HDL and none was
read on purpose. The chips pages carry facts graded from shipped IRIX binaries and are read under the rule that
implementers may read the reverse-engineering repositories.
