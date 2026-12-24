# The Octane port: NT 4.0 for MIPS on the SGI Octane and Octane2 (IP30)

Status: the owner approved the alias (replan ruling 15; QEMU commit `e5dd758b28e` is merged), and the port is started: see the [octane notebook](../notebooks/octane.md)
for what runs and where it differs from this design. The text below is the design as written, unreviewed.
Firmware route (owner direction 2026-11-26; [authentic-firmware, section 1.2](authentic-firmware.md#12-the-near-term-rung-chain-loading-from-the-stock-prom)):
the target is the O2's shape, a little-endian module variant and a little-endian rebuild of the IP30 PROM with the ARC layer inside
(not started); a stock-PROM chain loader does not apply, since a stock big-endian PROM cannot run on a little-endian CPU. **`ntarc` at the
reset vector (proven, being retired)** is what runs today and stays as the proving path until then; **rebuilt PROM (later)** is the
target's second half, and [section 13](#13-the-route-to-nt-through-the-rebuilt-prom) sets out the route to it (slice 1 of the rebuild is complete). Section 8 below describes the older netboot-and-restart hand-off. Names are placeholders: "the Octane port" throughout.

Ratings are the six of QEMU's SGI manual pages: **established** (a published specification or a measurement on the owner's
Octane2 states it), **observed** (a shipped binary, capture, model source or run shows it), **software expectation** (a public
driver or shipped code assumes it), **inferred**, **approximation** and **unknown**. Choices carry no rating. Sources are
the [Octane feasibility note](../research/octane-feasibility.md), the [memory escape note](../research/octane-memory-escape.md),
the [NT requirements note](../research/nt4-mips-requirements.md), the [OrigiNT design](origint-nt-platform.md) and its
notebook, the run tool's IP30 datasheets and research notes, the QEMU `sgi-origami` branch at `bee53b3eb8f`, and iris's IP30
model notes. Section 10 lists them with revisions.

## 1. Summary

- NT 4.0 for MIPS needs RAM at physical 0 and at 6 MiB, reached through KSEG0. On every Octane, RAM starts at physical
  `0x20000000` and the only RAM below 512 MiB is a 16 KiB window at 0.
- Re-examined from scratch, **no faithful route exists**. Five routes were weighed ([section 2](#2-the-memory-problem-every-route));
  four are dead for stated reasons, and the fifth, a wider low alias in the emulator, invents hardware behaviour.
- The Octane is already an emulator-only target for a second reason: byte order is latched at cold reset, and running
  little-endian needs the same kind of labelled restart the Origin models already carry. No real Octane can run NT under
  any route in this document.
- If the owner approves the alias, the Octane port is a small step from OrigiNT: the Bridge, IOC3, ISP1040, R10000 cache,
  display and devarc work carry over, and the Octane is *simpler* than IP27 for device access because every onboard device
  sits inside KSEG1. New work is the HEART interrupt and clock code, the DS1687 clock and NVRAM, the memory and DMA offset,
  and two QEMU machine properties.

## 2. The memory problem, every route

### 2.1 What NT needs

| Need | Basis | Rating |
|---|---|---|
| `OSLOADER` and `SETUPLDR` are MIPS ECOFF linked at `0x80600000` with no relocation entries (NT 3.5, 3.51 and 4.0; NT 3.1 keeps relocations the ARC firmware never applies) | header parse of the shipped images, memory escape note section 2 | observed |
| The loader builds its heap and every address it hands the kernel as `0x80000000 \| (page << 12)`, so pages must sit below `0x20000` | `BlMemoryInitialize` at `0x80602b6c` to `0x80602b84` | observed |
| The kernel copies its exception vectors to `0x80000000` to `0x80000400` and reads the SPB at `0x1000` | `NTOSKRNL.EXE` `0x122a0c` to `0x122ae8` | observed |
| The memory manager takes the PFN database from a free descriptor whose last page is below `0x20000`, addresses it through KSEG0, and bug-checks `0x7d` with fewer than 1024 free pages | `0xc7b14` to `0xc7bc0`, `0xc7f04` | observed |
| KSEG0 and KSEG1 are fixed windows onto physical `0` to `0x1fffffff`; the TLB does not translate them and no CP0 register offsets them | R10000 User's Manual | established |

### 2.2 What the Octane has

| Fact | Basis | Rating |
|---|---|---|
| RAM starts at physical `0x20000000` | OpenBSD `ip30.h`, Linux `mach-ip30/spaces.h` | software expectation |
| HEART bank descriptors hold a 9-bit base in 32 MiB units, added to `0x20000000`. The 6.5.30 PROM probes with base `0x40` at physical `0xa0000000` and never writes a base that lands below `0x20000000` | PROM disassembly, unpublished note `ip30-prom-memory-binary-20260927` | observed |
| Below 512 MiB only a 16 KiB window at 0 is RAM: on the owner's Octane2 (HEART revision F, 256 MiB) a store at `0x3000` reads back, `0x3ffc` reads, `0x4000` and `0x20003000` take data bus errors | owner's PROM monitor capture, 2026-10-27 | established for that board |
| SGI's 6.5.7 software names the window's size as `0x4000`, says HEART revision B onward provides it, treats `0x0` to `0x1fff` as allocatable and reserves `0x2000` to `0x3fff`, and its diagnostic expects the first 16 KiB above `0x20000000` to fault on revision B and later | the unpublished `ip30-low-memory-source-facts` note (cleared to read) | software expectation |
| No register in any held source sizes or moves the window. The chips census of 41 HEART registers names MEMCFG0 to 3, MEM_ARB, SDRAM_MODE, MEM_REF and MODE as the memory-related ones | chips `devices/heart/registers.md` | observed (absence among registers shipped code touches) |
| No HEART specification is held; a Library search for one on 2026-11-23 returned only our own datasheets, the OCTANE Technical Report and the IDE reference guide | Library, artifacts mode | observed |

### 2.3 Routes

| # | Route | Works? | Cost | Fidelity |
|---|---|---|---|---|
| A | A HEART register or mode that maps RAM low | No known mechanism | — | — |
| B | Relink or relocate osloader | No | — | — |
| C | A pre-kernel shim that maps a low window through the TLB | No | — | — |
| D | Patch the loader and kernel | In principle | a port of NT's memory manager | faithful hardware, unfaithful NT |
| E | Emulator-only wider low alias | Yes, in the emulator | a few lines and one qtest in QEMU | **invents hardware behaviour** |

**A. Hardware that maps RAM low.** Three candidates, none usable.

1. *A HEART memory configuration bit.* None is known. The MODE register's bits are all named by Linux `heart.h` and the
   PROM's decode table and none relocates memory (software expectation). The memory registers the PROM touches set
   SDRAM timing, refresh and bank descriptors only (observed). Absence of evidence in a census that covers only registers
   shipped code touches is not proof; a HEART specification would settle it.
2. *A wrapping bank base.* If HEART formed the bank address as `0x20000000 + base × 32 MiB` modulo 2^34, a base of `0x1f0`
   or above would land at physical 0. This is arithmetic on a guessed adder width (unknown). Nothing shipped writes such a
   base, so no capture can show it. Even if it worked, the precedence against the 16 KiB window is unknown and the stock
   PROM would have to be replaced to write the descriptor.
3. *A larger alias with larger DIMMs* (`0x40000000` or `0x80000000` has been suggested). Unknown, untestable on the owner's
   256 MiB board, and above KSEG0 in any case, so it would not help.

   One further detail from SGI's software: the window is said to exist from HEART revision B on, which hints that revision
   A differed (software expectation for B; nothing is known about A). No revision A board is owned or modelled, and nothing
   says it had *more* low memory.

   Verdict: not usable as a plan. Only a HEART specification or a hardware test can move this, and no test is proposed
   ([section 3](#3-the-decision-the-owner-must-make) says what one would involve).

**B. Relink or relocate osloader.** The NT 4.0 loader carries no relocations (`nreloc` is 0 in all six sections, ECOFF
flags `0x103`, relocation info stripped: observed), so it cannot be moved without re-deriving every absolute address by hand.
NT 3.1's loader keeps 2,382 `.text` relocations, but it is a different loader for a different kernel. More to the point,
moving the loader would not help: its heap and every page address it gives the kernel are KSEG0 by construction
([2.1](#2-1-what-nt-needs)). Dead.

**C. A shim that provides a low window through the TLB.** KSEG0 is not translated: an access to `0x80600000` reaches
physical `0x600000` whatever the TLB holds (established). The loader executes *from* KSEG0, and the kernel's vectors, image,
PFN database and zero-page and copy-page paths all use it ([2.1](#2-1-what-nt-needs)). A mapped window in KSEG2 would be
ignored by every one of them. The kernel's identity-mapped KSEG0 assumption kills it outright. In QEMU the equivalent
would be a change to the MIPS target's address translation, which is core QEMU and off limits. Dead.

**D. Patch the loader and kernel.** The kernel's vector copy fits the existing window, so that is not the obstacle. The
obstacle is everything else: 101 `lui rX,0x8000` sites in the loader, 234 in kernel `.text` and 23 in `INIT` (counted, not
classified), a kernel text of `0xee1c8` bytes that has to run from KSEG0 or be moved to mapped space, a PFN-to-virtual
scheme to replace, the TLB refill template to offset by `0x20000` pages, and the same audit of the HAL and every driver
that converts pages through KSEG0. That is a port of NT's memory manager in binary form, with a silent wrong address as
the failure mode. It also edits Microsoft's binaries, which a patched CD already does for one `.sif` line but not for the
kernel; distributing a patched kernel is a licensing step the project has not taken. It keeps the hardware faithful and
makes NT unfaithful. **Rejected**: high cost, high risk, and still no real Octane to run it on (byte order,
[section 4](#4-byte-order)).

**E. Emulator-only wider low alias.** Make QEMU's processor-visible alias at physical 0 larger than 16 KiB, behind a
named non-hardware machine property that is off by default. Machine-side only: `HEART_SDRAM_BASE_SIZE` is the alias size
and the alias already views bank 0's first unit, so up to 32 MiB is one constant and more needs the alias to reach the
bank's backing directly (observed, `hw/misc/sgi-heart.c`). The ceiling is HEART's registers at `0x0ff00000`. NT's loader
and kernel run unmodified. It is **not hardware-faithful**: it states a capability no evidence gives HEART.

### 2.4 Verdict

**No faithful route exists.** A, B and C do not work; D works only by rewriting NT and is rejected; E works and invents
hardware. This document does not assume E is approved.

## 3. The decision the owner must make

**Question.** May QEMU's `octane` machine carry a labelled, off-by-default property that widens HEART's low alias from
16 KiB to a chosen size (proposed: 128 MiB, four 32 MiB units of bank 0), so that NT can run on an emulated Octane?

**What approval means.**

- The model gains one more non-hardware property, documented in the QEMU IP30 manual page with rating *approximation*,
  with the measured 16 KiB behaviour as the default and the owner's capture as the discriminating qtest (a store at
  `0x4000` bus-errors with the property off and succeeds with it on).
- The Octane port can never run on a real Octane or Octane2, and nothing it shows is evidence about HEART. Any NT
  behaviour it reaches is "NT on an Octane-shaped machine that never existed", and every write-up must say so.
- Cost in QEMU: a few lines and one qtest, no core change, plus the byte-order properties of [section 4](#4-byte-order).

**Why it is less of a step than it looks.** The real Octane is already out of reach: the CPU's byte order comes from a
mode word HEART drives at cold reset, from a source nobody has identified (unknown), and the stock PROM restarts
big-endian. The Origin models already carry a landed, reviewed emulator-only byte-order restart for the same reason
(`x-cpu-byte-order`, QEMU `ip27.rst`). So the alias does not close off a hardware path that otherwise exists.

**Why it is still a bigger step than the byte-order restart.** The restart stands in for something the hardware can do
(an R10000 *can* start little-endian if the mode word says so; established). The alias stands in for something no
evidence says any Octane can do. It changes the machine's memory map, which is the most basic fact a model states.

**The alternatives.**

| Option | Result | Cost |
|---|---|---|
| 1. Approve the alias | the Octane port proceeds as below | one approximation in QEMU; a fictional memory map, labelled |
| 2. Park the Octane | NT stays on the O2, Indy and Origin machines; the Octane and Indigo2 R10000 stay out, as the plan says today | none |
| 3. Seek the hardware answer first | a HEART specification (none held), or a hardware test on the owner's Octane2: write a bank descriptor with base `0x1f0` and read physical 0. Not proposed: MEMCFG writes move the RAM the PROM monitor is using, the effect is unknown, and the project's rules require a separate proposal and the owner's agreement | owner effort and some risk to the only Octane2, for a route that still needs the byte-order restart |
| 4. Patch NT (route D) | a fork of NT's memory manager | large; rejected above |

**Recommendation.** If the Octane is wanted for its own sake, option 1, and only as an emulator target. If the aim is NT on
as many *real* SGI designs as possible, option 2: the Octane adds no hardware path, and its device set (Bridge, IOC3,
ISP1040, XIO) is already exercised by OrigiNT on the Origin 200 and Origin 2000. Option 3 is the only one that could ever
produce a faithful answer, and its payoff is small because byte order stays emulator-only.

Everything below assumes option 1.

## 4. Byte order

| Fact | Rating |
|---|---|
| The R10000 and R12000 load their mode bits, including BE, from SysAD during a cold reset; a soft reset keeps them; software cannot write Config.BE | established (R10000 UM v2.0 sections 8.3 to 8.5) |
| On IP30 HEART is the external agent that drives them; where HEART gets the word is undocumented, and no known HEART bit selects byte order. HEART STATUS bit 8 reads set (big-endian) on the owner's Octane2 | established (OCTANE Technical Report p. 2-16; STATUS read); source of the word unknown |
| Status.RE reverses byte order in user mode only | established |

So, yes, byte order is latched at reset on IP30, and no running program can change it. The Octane port follows OrigiNT's
handover: the stock PROM netboots a big-endian ELF64 stage, which writes a handover block and stops; the harness then
restarts the CPUs little-endian at an entry address in RAM.

QEMU needs the IP27 properties ported to `octane`: `x-cpu-byte-order` and `x-restart-entry` (QEMU `bee53b3eb8f`,
*approximation*, reviewed for IP27). The entry address is taken through KSEG0, so it must land in the low alias, which is
one more reason the alias is a precondition. HEART STATUS bit 8 should follow the CPUs' byte order after the restart; that
is a model choice (unknown on hardware).

HEART's and the Crossbow's 64-bit registers seen by a little-endian CPU are undocumented (unknown). As OrigiNT does for the
Hub, the HAL reaches them through one constant, `HeartRegSwap`, and the model owner decides value-preserving or
byte-reversed; the port works with either. The Bridge's documented little-endian system mode is already in QEMU (landed
for OrigiNT) and the Octane's onboard Bridge is the same model.

## 5. The machine as NT sees it

| Physical | Reached through | What | Rating |
|---|---|---|---|
| `0` to alias size | KSEG0, KSEG1 | RAM (bank 0's first bytes) with the alias; 16 KiB without | approximation (above 16 KiB) |
| `0x0ff00000` | KSEG1 `0xaff00000` | HEART processor interface: masks, ISR, count, compare, MODE | software expectation; descriptors read there on the Octane2 (established) |
| `0x10000000 + (w << 24)` | KSEG1 | widget small windows: Crossbow (0), HEART (8), graphics (9 to 12), PCI module (13), onboard Bridge (15) | software expectation; widget 8 and 15 established |
| `0x1f200000`, `0x1f400000`, `0x1f600000` | KSEG1 | ISP1040 0 and 1, IOC3 device windows on the onboard Bridge | established (Device registers read on the Octane2) |
| `0x20000000 + alias size` up | mapped pages only | further RAM | software expectation for the base |

The key difference from IP27: **every onboard device and the PCI module's Bridge sit inside KSEG1**, with plain 32-bit
uncached accesses and no special attribute. OrigiNT needed a KX window, a wired TLB entry and a rewritten refill handler
because IP27 I/O space lies outside KSEG1 and needs EntryLo's uncached attribute. On the Octane none of that applies: an
ordinary NT PTE with cache algorithm 2 reaches a widget (inferred from the KSEG1 reads; to be confirmed at milestone 3), so
`MmMapIoSpace` and `VideoPortMapMemory` work unmodified. HEART's 64-bit registers need `ld` and `sd`, which OrigiNT showed
are legal in the 32-bit kernel on the R10000 (observed, OrigiNT spike).

Firmware reports the alias as RAM, marks `0x20000000` to `0x20000000 + alias size` as unavailable (the same bytes, already
reachable at 0), and may describe RAM above that as free. Whether NT 4.0 uses pages above `0x20000` without trouble is
unknown here; the first milestones report only the alias.

## 6. The HAL

Everything in OrigiNT's HAL section that is not about the Hub carries over: export set, phases, `IrqlTable`, R10000 caches
(both ways always, no secondary instruction cache), the Bridge window allocator and configuration-space code, the IOC3
console and `SIO_IR` shadow, restart structure, `KdPort*`. This section gives what differs.

Both reset paths (`ip30/prom/src/le.rs` and `devarc/src/ip30.rs`) set Config.K0 to 5, coherent, on both processors: NT takes it
as the cache field of every PTE it builds, as on the Origins ([gap IP30-30](../status/gaps/ip30.md)).

**Register access.** One crate (placeholder `ip30hw`) with `heart64` (`HeartRegSwap`), and the Bridge and PCI accessors
moved out of `ip27hw` into a shared crate. Device addresses are KSEG1 pointers; no KX window, no wired entry, no refill
extension.

**Interrupts.** HEART has 64 vectors in five levels: level 0 (vectors 0 to 15) to IP2, level 1 (16 to 31) to IP3, level 2
(32 to 49, including the IPIs 46 to 49) to IP4, the HEART timer (vector 50) to IP5, errors (51 to 63) to IP6 (software
expectation: Linux `heart.h`, QEMU `ip30.rst`). The Bridge raises a vector by an XIO write to HEART; `INT_ADDR(pin)` names
HEART's widget (8) and the vector (Bridge spec Table 35, established; target encoding for HEART software expectation). The
HAL owns the choice:

| Cause line | Source | Use | IRQL |
|---|---|---|---|
| IP0, IP1 | software | APC, DPC | 1, 2 |
| IP2 | HEART level 0 under this CPU's mask | every Bridge device interrupt, one vector per pin, chosen clear of the vectors Linux reserves | 3 |
| IP3 | HEART level 1 | unused at first | 3 |
| IP4 | HEART level 2 | IPIs (stage 3) | 7 |
| IP5 | HEART timer | fallback clock | 7 |
| IP6 | HEART errors | log and bug-check | 7 |
| IP7 | Count/Compare | system clock | 7 |

The dispatcher reads HEART's ISR, ANDs it with the CPU's mask, and services the highest set vector, clearing it by writing
HEART's clear register (software expectation: Linux). The pin numbers follow the PROM's assignment on IP30: ISP1040s on
pins 0 and 1, IOC3 Ethernet on 2, IOC3 SuperIO on 4 (software expectation; feasibility section 4). One storm test per
source, as OrigiNT.

**Clock.** Count/Compare on IP7 at 10 ms. Count is half the pipeline clock (established). The HAL calibrates it against
HEART's 52-bit counter at 12.5 MHz (software expectation: Linux calibrates the same way) and uses that counter for
`KeQueryPerformanceCounter`. Fallback clock: the HEART compare on IP5.

**DMA.** The Bridge's 32-bit direct map sends PCI `0x80000000` up to widget 8 (HEART); the PROM leaves the offset 0
(observed). A bus master therefore addresses SDRAM at `0x20000000` and up. The HAL's logical address for a physical page
`P` is `0x80000000 + sdram(P)`, where `sdram(P)` is `P + 0x20000000` for a page in the alias and `P` above it. This is the
one place the alias leaks into the HAL, and it is one function. Whether a bus master reaches SDRAM's first 16 KiB is
unknown on hardware (the model allows it); the HAL never gives a device a buffer there. HEART's I/O coherence is unknown
after the PROM; the HAL flushes around DMA, which is correct either way and free in QEMU, which models no caches.

**Restart.** IRIX calls ARCS Reboot, and halts through ARCS Restart on every processor (established, chips `platforms/ip30/restart-halt-and-power-off.md`); the HAL calls the little-endian layer's entry when the SPB is ours, and the layer's exit does this: flush caches, set HEART MODE `SW_RST` (bit 22, the bit the stock PROM sets; software expectation, chips `platforms/ip30/dual-processor.md` G13) and spin. The
model comes back big-endian, the PROM netboots the stage again, and the harness repeats the handover. The alias and
byte-order properties are machine state and survive. Power down runs IRIX's DS1687 sequence (`crates/ds1687`).

**Calendar clock and boot variables.** The Octane has a DS1687 behind IOC3's byte bus, not the Origin 200's M48T35
(software expectation; the unpublished `ioc3` note). New code: BCD clock registers and the NVRAM the PROM's environment uses. Until the
NVRAM layout is read from the chips IP30 pages, every boot variable lives in the small file on the system partition that
OrigiNT already uses for variables without a PROM field.

## 7. Drivers and devices

| Piece | Verdict | Basis |
|---|---|---|
| SCSI: two onboard ISP1040s | **stock `ql10wnt.sys`**, unchanged from OrigiNT. Same PCI ID (`1077:1020`), same Bridge little-endian path, already booted NT from disk on the emulated Origin 200 | observed (OrigiNT notebook); `TXTSETUP.SIF` `[Map.SCSI]` |
| Keyboard and mouse: IOC3 controller | OrigiNT's new port driver, unchanged | software expectation (same IOC3) |
| Serial: IOC3 UARTs | stock `serial.sys`, untested, as OrigiNT; with KSEG1 the port-address question OrigiNT left open does not arise if `HalTranslateBusAddress` returns a KSEG1 pointer | inferred |
| Network | IOC3 Ethernet has no NT driver. First: QEMU's `pcnet` or `tulip` in the PCI module with stock `amdpcn.sys` or `dc21x4.sys`, as OrigiNT plans | inferred, not run |
| Display | **headless first**. ImpactSR and VPro (Odyssey) have no NT driver and no linear frame buffer; out of reach. Second: QEMU's `VGA` in the **PCI module** (`sgi-octane-pci-cage` at widget 13, a real three-slot product: established, guide 007-3547-001) with OrigiNT's `originfb.sys` under stock `framebuf.dll`. The owner's Octane2 has no PCI module, which does not matter for an emulator-only target | observed for OrigiNT's display; Octane placement inferred |

**As built, 2026-12-10 (host-tested, no guest has run it).** The table above is the original plan. The Octane now has its own drivers and Setup sets: `ioc3net` (Ethernet), `ioc3ser` (port B as a COM port, ahead of stock `Serial`, claimed over the HAL's report of both ports), `rad1` (audio), `mgras` (IMPACT) and `odsy` (VPro), installed by `ip30/setup`, `ip30/setup-octane2`, `ip30/setup-vga`, `ip30/setup-vga-octane2` and `ip30/setup-vga-mp` as OEM entries under their own names ([the Octane directory's README](../../ip30/README.md#setup)). The stage names its configuration tree as the stock 6.5.30 PROM does (root `SGI-IP30`, `heart`, `ioc3`, `IP30 tty`, `pckbd`, `pcms`, processor names from the PRId implementation), scans the XIO ports in slot order (A 12, B 11, D 10, C 9; the PCI module is 13) and keeps the SCSI identifier `QL10WNT`, where the PROM says `QLISP1040`, because the CD's `[Map.SCSI]` matches it. The HAL reads the station address from the IOC3's one-wire bus (Search ROM, Match ROM, both CRCs) and writes the boot variables to the flash PDS. The HAL arms each processor's debugger-stop and bus-error vectors, the stage places the PCI module's and adapter's BARs by the PROM's rule, and a 16 MiB display BAR is reached through a wired page (all host-tested, none run on a guest). `octane-net` and `octane-serial` exist and have not run. Not done: the cause of the first two-processor STOP 0xA, and whether the HAL's own resource assignment keeps the PROM-placed BARs.

The PCI module's Bridge is a second Bridge on its own widget. Its device windows sit in widget 13's small window, in KSEG1,
so the window allocator needs a widget number and nothing else.

## 8. Firmware

Read first the route in the status note at the top. What follows is the earlier plan, kept for its detail.

**devarc first.** OrigiNT's chain carries over: stock IP30 PROM, big-endian ELF64 stage netbooted from the harness's TFTP
directory (the PROM boots only 64-bit ELF of its own byte order: inferred from its strings), handover block, harness
restart little-endian into devarc in the alias. New for IP30, all in devarc's board layer:

- link devarc into the alias (its data page at `0x2000` falls in SGI's reserved half of the window, which no longer
  matters after the handover);
- memory descriptors from the handover block: the alias as free, the `0x20000000` copy as unavailable, the loader block at
  6 MiB, `0x0` to `0x1000` and the SPB page as firmware-permanent;
- the configuration tree with an R10000 or R12000 CPU, one `SecondaryDcache`, the ISP1040 adapter matching `QL10WNT`, the
  IOC3 serial, keyboard and pointer, and the platform configuration data (board kind, HEART revision, alias size, Bridge
  widgets, IOC3 pin, memory banks);
- the polled ISP1040 driver, IOC3 console, FAT and ISO 9660 readers, `Execute` of the loaders: OrigiNT's, unchanged.

The SPB at `0x1000`, the exception vectors and the GDA and CPU records SGI places at `0x400` and `0x600` all lie inside the
original 16 KiB. NT overwrites `0x400` with its vector copy; nothing reads SGI's records after the handover.

The rebuilt PROM of the [PROM pipeline](prom-rust-pipeline.md) is the target, with a little-endian module variant, and removes the handover.
For the Octane it would also need HEART memory bring-up, which the chips repository documents only partly (density
decoding unknown).

## 9. Milestones and acceptance tests

Each is a QEMU boot with a wall-clock cap of three times its first measured run. Loops are windo2's.

| # | Name | Acceptance |
|---|---|---|
| 0 | Owner's decision | section 3 answered; nothing below starts without option 1 |
| 1 | Alias and byte order in QEMU | qtests: with the alias off, a store at `0x4000` bus-errors and `0x20003000` bus-errors (the owner's capture); with it on, a non-palindromic word stored at `0x600000` reads back from bank 0's SDRAM view at `0x20600000`; after `x-cpu-byte-order=little` a stub at `x-restart-entry` reads Config.BE clear. Existing HEART and Octane qtests pass unchanged |
| 2 | Image shape | the Octane HAL builds; 69 exports equal the shipped set; host tests for HEART vector arithmetic, the DMA offset function, DS1687 BCD and the window allocator with a second widget |
| 3 | Handover and banner | the stock PROM netboots the big-endian stage; the harness restarts little-endian into devarc; `osloader` prints its banner on IOC3 UART A; the HAL prints HEART and Bridge identities, alias size and a measured Count rate within 1% of the model's, checked against HEART's counter; a read of the ISP1040 identity through an ordinary mapped page equals the KSEG1 read |
| 4 | Clock, interrupts, restart | 100 ticks per HEART-counter second within 1; boot reaches bug check `0x7B`; `HalReturnToFirmware(Reboot)` brings back the PROM banner and the handover repeats; an RTC set-and-read test within one second across the restart |
| 5 | Disk | `ql10wnt.sys` boots NT from the onboard ISP1040; OrigiNT's smoke driver checks sector 0, a 1 MiB file CRC, a three-page scatter read and an interrupt count equal to completed requests, with a buffer placed in the alias so the DMA offset is exercised |
| 6 | Console and keys | stock `serial.sys` echoes a line; the IOC3 keyboard driver delivers a `sendkey` sequence |
| 7 | Display and network | with `VGA` in the PCI module, `originfb.sys` brings up the logon screen at 800x600, 16 bits (screendump crop hash); with `pcnet` or `tulip` in the PCI module an ARP exchange appears in QEMU's network dump |
| 8 | Octane2 | milestones 3 to 5 repeat with the R12000 module (the kernel's generic path; the shared notebook's PRId 0x09 note applies to the cache code) |
| 9 | Second CPU | `NTKRNLMP.EXE` with two CPUs: IPIs through HEART vectors 46 to 49, devarc's park loop, the OrigiNT SMP tests |

## 10. Shared with OrigiNT, and new

| Shared, unchanged | Shared, moved into a common crate | New for the Octane |
|---|---|---|
| `ql10wnt.sys` path, `originfb.sys`, IOC3 keyboard driver, smoke driver | Bridge accessors, window allocator, configuration space, `INT_ADDR` programming (from `ip27hw`) | HEART register access, interrupt dispatcher and IRQL table |
| R10000 cache routines, `hal-common` exports, IRQL and clock arithmetic | IOC3 UART console and `SIO_IR` shadow | HEART counter calibration and performance counter |
| devarc's ARC vector, FAT, ISO 9660, ISP1040 polled driver, loader execution | the handover stage and harness flow | DMA offset function; DS1687 clock and NVRAM |
| the toolchain, loops, install path | | devarc IP30 board layer and link script; QEMU alias property; QEMU byte-order properties on `octane` |

Not needed on the Octane, unlike IP27: the KX window, wired entry 4, the refill extension and the large-entry stub.

## 11. Risks and unknowns

| # | Item | Rating | What settles it |
|---|---|---|---|
| 1 | The owner declines the alias | decision | section 3 |
| 2 | HEART and Crossbow 64-bit registers for a little-endian CPU | unknown on hardware | a model decision; the HAL works either way |
| 3 | Ordinary NT PTEs reach widget space with cache algorithm 2 | inferred | milestone 3's mapped-versus-KSEG1 read |
| 4 | NT 4.0 with RAM above `0x20000` pages | unknown | a later run that reports RAM above the alias |
| 5 | HEART I/O coherence after the PROM | unknown | none needed in QEMU; the HAL flushes |
| 6 | Bridge-to-HEART interrupt target encoding and the vectors Linux reserves | software expectation | milestone 4 storm tests |
| 7 | The PROM's netboot of the big-endian stage on the Octane model | inferred | milestone 3 |
| 8 | DS1687 NVRAM layout of the PROM's environment | unknown | the chips IP30 pages; until then, the file on the system partition |
| 9 | Whether any real HEART can place RAM low (wrap, revision A, a register) | unknown | a HEART specification, or an agreed hardware test |

## 12. Sources and exposure

Read: shoji `main` at `072fa07` (plan, the three Octane and NT notes above, OrigiNT design and notebook, shared notebook,
exposure note); the run tool (`ip30-heart.md`, `ip30-machine.md`, `ip30-low-memory-source-facts.md`, the owner's
low-window capture, the PROM memory note); QEMU `sgi-origami` `bee53b3eb8f` (`hw/mips/sgi/octane.c`,
`include/hw/misc/sgi-heart.h`, `docs/system/mips/sgi/ip27.rst` byte-order properties, `hardware/pci-expansion.rst`); iris
`clanker/devices/ip30-low-memory-aliases-sdram.md` and `ip30-memory-past-4gb-takes-a-16gb-window.md`; one Library search
for a HEART specification. `ip30-low-memory-source-facts.md` derives from restricted IRIX source; the owner ruled it fine to
read on 2026-11-23 and it carries no exposure. Not opened: IRIX source, the restricted software store, leaked Windows
source, the Windows Research Kernel.

## 13. The route to NT through the rebuilt PROM

The primary route of the status note: a little-endian build of SGI's IP30 PROM 4.17 with the ARC layer (`ntarc`, feature `ip30`) as a segment of its image, started with a little-endian CPU module,
as the O2's `o2prom` is ([authentic firmware, section 1.2](authentic-firmware.md#12-the-near-term-rung-chain-loading-from-the-stock-prom)). Ratings are section 1's. "Measured" means a number from a run or a count in this repository;
"estimate" means it is not.

**Where the rebuild stands (measured).** The PROM image is 879,312 bytes: 1,766 functions, 501,788 bytes of code. Slice 2 (reset to `Re-Initializing PDS`, 42,463,254 instructions; it contains slice 1, which ends at `NVRAM checksum is incorrect: reinitializing.`) executes 222 functions,
62,260 bytes, and all 222 are rebuilt. Slice 3 (reset to the PROM's first graphical screen, 302,541,482 instructions; it contains slice 2) executes 397 functions, 131,292 bytes: 342 are rebuilt and 55 (49,980 bytes) are not. 345 functions, 81,412 bytes (16.2% of the code), are rebuilt in all; 225 of them are in slices 1 and 2,
where the hybrid compares identical to stock on QEMU's `octane` in requests (272,854), RAM stores (32,586 folded records) and console (144 bytes). 1,421 functions, 420,376 bytes of code, are not rebuilt.

**What a rebuild that can hand over needs, in order.**

1. **More big-endian slices, each captured twice and compared.** The comparison method is the one slice 1 uses ([README](../../ip30/prom/README.md)); slices 1 and 2 end at a console line, which is a stop text, and slice 3 ends at the first run of a named block, since the serial console says nothing more. How far the stock PROM goes is measured once, on QEMU's `octane` with a fresh NVRAM and clock and the same settings as slice 1, cut at 3,000,000,000 instructions (a block-only trace, [metadata](../notebooks/prom/ip30-slice1/meta-long-stock.json)): the serial console shows nothing past `Re-Initializing PDS`, so no menu, prompt or banner is reached on it in that many instructions. The reason is that with the graphics board fitted the PROM's console is its framebuffer: a screendump at instruction 303,000,000 shows the Octane welcome picture and a dialog `Running power-on diagnostics...` ([screendump](../notebooks/prom/ip30-slice3/gfx-stock.png)), and from instruction 302.5 million the PROM sits in a wait that reads what looks like a real-time clock about every 63,000 instructions (slice 3, [slice notes](../../ip30/prom/slices.d/s3.txt)). The functions it has run, counted by the distinct translation blocks in them: 211 by instruction 40,000,000, 305 by 100,000,000, 399 (132,668 bytes) by 500,000,000, still 399 at 2,000,000,000, 401 at 2,500,000,000 and 474 (158,104 bytes) at 3,000,000,000, of which 281 (101,592 bytes) are not in slice 1. The plateau is a stretch of about 2,000,000,000 instructions that runs no new code (inferred: a wait or a loop that a slice would have to fold, as slice 1 folds its polls), and the count was still rising when the run was cut, so the extent of the PROM's start-up is not known; 474 functions is a floor. The slices that follow, by what the stock run prints: the rest of start-up after the NVRAM notice (`WARNING: Bad/Uninitialized Flash Persistant Data Storage Header` and `Re-Initializing PDS`, measured), the PROM's copy of itself to RAM if it makes one (slice 1 runs from flash with 25 blocks in RAM, so the copy comes later; unknown), the device probe, and the first prompt or menu (not reached, not measured).
   Until the whole path to the point of hand-over is rebuilt, the part that is not would stay SGI's bytes in the hybrid, as it does today. That is fine for a big-endian comparison and impossible for a little-endian image (a big-endian instruction stream cannot run on a little-endian CPU), so the little-endian build waits for the last of these slices, or for a declared stand-in per unrebuilt function.
2. **The little-endian build (step 2 of the ladder).** The same source built for a little-endian target, compared under the byte-address rule (authentic firmware, section 1.1). The 175 assembly functions are SGI's instruction words, which assemble the same for either order, but each function that reads or writes a device register wider than a byte needs its reads put back in the register's order, since a little-endian CPU reaches the same bytes at the same addresses and reads them reversed; the Rust functions already use accessors. How many of the 175 touch a register wider than a byte is not counted (estimate: most of the boot-stage and Bridge and HEART routines do). What HEART does for a little-endian CPU is unknown (risk 2 above), so agreement here shows the accessors follow the rule, not what the chip does.
3. **The ARC layer as a segment.** devarc's `ip30` front-end today starts at the reset vector and writes HEART's bank descriptors itself (`x-heart-bank-wrap`, ruling 15, declared). Inside the rebuilt PROM it is entered the way `o2prom` is, from the PROM's start-system step after the PROM has done the hardware set-up, so what it keeps is the part the PROM does not do: the bank wrap, the Bridge, the ISP1040 probe and the tree. Which of those SGI's code already does on the Octane is not known and is read off the slices of step 1.
4. **Acceptance.** A check named for the machine, like `o2-prom-desktop`: the little-endian image on the little-endian module reaches the desktop with System Properties or winmsd showing the SGI system details. Today the Octane reaches the desktop by devarc at the reset vector in 190 s on QEMU ([octane notebook](../notebooks/octane.md)); the check keeps that as its reference.

**What "a module ROM variant at launch" means.** The byte order of an Octane is not set by its firmware: no HEART field selects it, the PROM never tests it and no firmware path changes it (authentic firmware, section 11.2.5; chips `51587d93`). The first instruction fetch cannot come from the PROM
either, since the boot flash sits behind the Bridge. The order is therefore a property of how the machine is built: a CPU module population, inferred to supply the mode word that HEART forwards, with HEART STATUS bit 8 reading set (big-endian) on the owner's Octane2 (established, a read). Starting
the little-endian rebuild is thus a launch-time choice, as the O2's `big-endian=off`: the launch picks a little-endian module and the little-endian image together, and nothing at run time switches. In the model today the only way to get that is the emulator property `x-cpu-byte-order=little`, which is the proving path and is labelled one; the module variant becomes the authentic launch option when
RE-9 names where the mode word comes from. There is no dual-boot Octane image until then: an Octane runs IRIX from SGI's big-endian PROM or NT from the little-endian one, chosen at launch. The two builds together are estimated at about 834,000 bytes deflated (authentic firmware, section 11.3), against a flash part that is not identified (QEMU's `octane` has 1 MiB).

**Built, not run (2026-12).** The little-endian image exists as a reset path and hand-over, not as the function-by-function rebuild: [`ip30/prom`'s little-endian build](../../ip30/prom/README.md#the-little-endian-build) (feature `nt-handover`) does the reset, the bank wrap and the console in Rust, reads the layer from a flash slot, writes the saved-data record the Origins' layers read, and enters devarc's `ip30chain` layer. It replaces the reset-vector stage's start-up on this route; the stage's device set-up after RAM (Bridge slots, ISP1040, the tree) stays the layer's. Steps 1 to 3 above (the later slices and the byte-order pass over the 305 big-endian sequences) are still open, and the PROM's own HEART memory bring-up is unknown, so the image relies on the model's preset bank descriptors. The layer now describes the RAM the descriptors give: HEART's registers carved out, the rest free and cut at 512 MiB.

**What stays declared** after this route: the low-RAM alias or the bank wrap (ruling 15), `x-cpu-byte-order` until RE-9, and any chip behaviour for a little-endian CPU that the accessor rule only assumes.
