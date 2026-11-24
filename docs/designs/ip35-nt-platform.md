# The IP35 port: NT 4.0 for MIPS on the Origin 300, Origin 3000 family, Onyx 3000, Fuel, Origin 350, Onyx 350 and Tezro

Status: stage 1 started, not reviewed. The Origin 300 HAL, the `ntarc` front-end and `crates/bedrock` exist (shoji, 2026-11-24).
On QEMU's `origin300` NT 4.0 starts through the NT ARC stage, prints the HAL's banner, and reaches STOP 0x7B with `ql10wnt` off, or,
with the held option-slot interrupt change (QEMU an earlier change), boots from an ISP1040 option card to the Begin Logon screen on QEMU's VGA
card. The [ip35 notebook](../notebooks/ip35.md) has the evidence and says what is unverified. Everything else here is still a design:
no keyboard, serial or network driver, no second processor, no Fuel, Origin 350 or Origin 3000. Differences from this design that the
first runs forced: the stage, not devarc, is the firmware (a RAM disk cannot be loaded, since no RAM answers before the Bedrock's
memory configuration is written, section 6.1); the HAL treats head E as PCI bus 0 and head F's IOC3 as private to itself, with one wired
pair for both heads; and Q4 splits into card placement, which the model accepts, and slot interrupts, which are the held change. It
is the IP35 counterpart of the
[OrigiNT design](origint-nt-platform.md) and follows it in structure; where a part is unchanged it says so and links
there rather than repeating it. The port lives in the shoji repository. Names of new crates and drivers are placeholders.

Ratings are the six of QEMU's SGI manual pages: **established** (a published specification states it), **observed** (a
shipped binary, capture or command run shows it), **software expectation** (a public driver or manual assumes it),
**inferred**, **approximation** and **unknown**. Choices carry no rating. "The IP35 spike" is the [IP35 NT path
spike](../research/spike-ip35-nt-path.md) (QEMU `31bd5b20a13` plus a throwaway branch), "the feasibility note" is the
[IP35 feasibility note](../research/ip35-feasibility.md), and "QEMU" without a revision means the `sgi-origami` branch at
`bee53b3eb8f` and its SGI manual pages. "XBridge spec" is the XBridge ASIC specification rev 0.5. No PIC specification
is held.

IP35 is a software platform name: the Origin 300 (IP45 board), Fuel (IP34), Origin 3000 C-brick (IP35), and the IP53
family (Origin 350, Onyx 350, Tezro; the IP59 board is the same family) all share the Bedrock node controller. They
split into two I/O families that matter more to NT than the node does:

| Family | Machines (QEMU name) | Bridge | Onboard I/O | Option PCI slots in the model |
|---|---|---|---|---|
| XBridge | Origin 300 (`origin300`), Fuel (`fuel`), Origin 3000 and Onyx 3000 (`origin3000`, I/O in a separate brick) | XBridge, heads at widgets 14 (E) and 15 (F) | IO8: ISP12160, IOC3 (UARTs, PS/2, Ethernet, clock), OHCI | Origin 300 head E devices 1 and 2 (**established**, owner's guide; empty by default) |
| PIC | Origin 350 (`origin350`), Onyx 350 (`onyx350`), Tezro (`tezro`) | PIC, two PCI-X heads at widget 15 | IO9: IOC4 (UARTs, PS/2, ATA, clock), ISP12160, BCM5701 | none usable: a second card on the PIC head was refused as reserved (**observed**, IP35 spike) |

## 1. Scope and shape

Stages, in order, each a QEMU boot with an acceptance test ([section 8](#8-milestones-and-acceptance-tests)):

1. **Origin 300, one node, one CPU running NT** (the other parked). The XBridge family comes first because the XBridge
   spec documents a little-endian host mode, the IOC3 is the chip OrigiNT already drives, and head E takes the same
   stock-driver PCI cards OrigiNT uses (ISP1040, VGA, PCnet or Tulip).
2. **Fuel**: the same board family with one processor and no option slots in the model. It needs the onboard ISP12160,
   so it waits for the new SCSI miniport of [section 5.1](#5-1-scsi).
3. **Origin 350 and Tezro**: PIC, IOC4 and the onboard ISP12160 and BCM5701. Gated on a decision about the PIC's
   little-endian behaviour ([section 2.3](#2-3-pic)), which no held specification settles.
4. **Origin 3000 and Onyx 3000 node 0**: a C-brick cabled to an I-brick's XBridge. Same chips as stage 1, different
   widget numbering.
5. **Two or more CPUs of one node.**

Out of scope: more than one node, NUMAlink and routers, VPro (Odyssey) and InfiniteReality graphics, IOC4 ATA, USB,
audio, the L1 as a console, power management and real hardware. The owner's Origin 350 is a later concern; the
byte-order question that decides it is in [section 2.1](#2-1-the-cpu).

| Piece | Role | Stock, adapted or new |
|---|---|---|
| HAL (`hal.dll`) | the 69 HAL exports, R14000 and R16000 caches, Bedrock interrupts and clock, XBridge and PIC PCI, restart, RTC | new, mostly OrigiNT's code over a Bedrock register layer |
| `ql10wnt.sys` over `scsiport.sys` with an ISP1040 card in head E | SCSI, stage 1 | stock |
| ISP12160 SCSI miniport | onboard SCSI, stages 2 to 4 | new |
| IOC3 keyboard and mouse port driver | PS/2 on IOC3 (stage 1) and IOC4 (stage 3) | OrigiNT's, with a second register base |
| `serial.sys` on IOC3 or IOC4 UARTs | serial ports | stock, untested |
| `amdpcn.sys` or `dc21x4.sys` with a NIC in head E | network, stage 1 | stock |
| IOC3 Ethernet and BCM5701 NDIS miniports | onboard network | new, later |
| `originfb.sys` with QEMU's `VGA` in head E | display | OrigiNT's, unchanged |
| devarc board layer for IP35 | development loader | new board file in devarc |

Build, install and the development loops are OrigiNT's and windo2's unchanged ([OrigiNT section
1](origint-nt-platform.md#1-scope-and-shape)). The target is the same: little-endian MIPS III, 32-bit pointers, KX clear,
soft float; `ld` and `sd` work in 32-bit kernel mode on the R14000 and R16000 (**observed**, IP35 spike).

## 2. Byte order

### 2.1 The CPU

| Claim | Rating | Source |
|---|---|---|
| R10000-family kernel byte order is mode bit 15, loaded at power-on or cold reset; a soft reset keeps it; Status RE affects user mode only | established for R10000 and R12000; inferred for R14000 and R16000 (no manual held) | R10000 user's manual v2.0 p.160 to 165, 247 to 248, 256; feasibility note section 1.1 |
| Every IP35 processor board in the model's catalogue carries bit 15 set in its mode word | observed | feasibility note section 1.2 |
| The IP35 PROM loads a mode word from flash offset `0x64`, writes it to Config and compares bits 15:0 and 24:16 with the read-back | established within PROM addresses `0x1fc00400` to `0x1fc00720` | feasibility note section 1.2 |
| What drives the mode bits at reset on IP35 (a board-coded part, Bedrock replaying the flash or EEPROM word, or a writable Config bit 15) | **unknown** | feasibility note hypotheses A, B and C |

So on real IP35 hardware there is no known route from SGI's PROM to a little-endian CPU, exactly as on IP27. The
emulator gets one through a property that is not hardware.

**QEMU's landed property does not reach IP35.** `x-cpu-byte-order` and `x-restart-entry` (QEMU `bee53b3eb8f`, manual
page "Changing the processors' byte order" on the IP27 page) restart every CPU in the chosen order, optionally at a RAM
entry, keeping the Hub, Bridge, Crossbow and RAM. They are registered on the shared SGI machine class, but the setter
finds its CPUs through the IP27 node array and refuses with "needs a running IP27 machine" when it finds none, which is
the case on every IP35 machine (**observed**, source). The restart work also calls the IP27 Hub's line resync. The IP35
spike's own property showed what an IP35 version needs beyond that (**observed**): the Bedrock's CPUs are created with
`start-powered-off`, which re-halts each CPU on every reset, so the restart must clear the halt as well; the Bedrock's
lines then need the same resync the Hub gets. Extending the two properties to the Bedrock nodes is QEMU item Q1
([section 7](#7-what-qemu-s-ip35-models-need)). It is an **approximation** for the same reason as on IP27: hardware
latches the mode bits only on a reset that restarts more than the processors.

A little-endian start from reset needs nothing more: the harness starts QEMU stopped, sets `x-cpu-byte-order=little`
with the entry left at 0, and resumes, so the CPUs take the reset vector little-endian and run the flash image. The IP35
spike showed the reset vector at `0xbfc00000` fetches correctly for a little-endian CPU (**observed**).

### 2.2 XBridge

The XBridge spec documents what NT needs, in the same shape as the Bridge's mode OrigiNT relies on:

| # | Assumption | Basis | Where it bites |
|---|---|---|---|
| X1 | Control register `0x24` bit 9, `SYS_END`, is "System Endianess 1 = Big, 0 = Little", reset value 1 | **established**, XBridge spec Table 42 (read from page images by the IP35 spike) | HAL check at phase 0 |
| X2 | With `SYS_END` clear and swapping off, the byte at processor address *a* reaches PCI byte lane *a* mod 4, and halfwords and words keep their bit order | **established** for Tables 125 to 127; Tables 117, 120 to 123 and 128 to 132 not read as images | every stock PCI driver |
| X3 | In a little-endian system bits 31:0 of a Crosstalk doubleword are the low-addressed word | **established**, XBridge spec p.201 | 64-bit accesses, register slots |
| X4 | Configuration cycles follow X2 | **unknown**: the text read does not say whether they follow `SYS_END` or the device swap bit. OrigiNT's Bridge change chose natural lanes as an approximation; the IP35 port asks for the same | `ConfigLane` constant |
| X5 | Head E's 64-bit slots place little-endian DMA by the 64-bit tables, not the 32-bit ones | **unknown**: the 64-bit little-endian tables were not read, and the model's 64-bit-slot placement for a big-endian system is already an approximation chosen to match a diagnostic | NIC rings and ISP queues in head E |
| X6 | The XBridge's own registers sit in data bits 31:0 of each slot, so a little-endian CPU finds them at the slot offset, not offset + 4 | **inferred** from X3; the QEMU Bridge change answers at both offsets as an approximation | HAL init, interrupts |
| X7 | Clear device swap bits first and `SYS_END` last, as on the Bridge | **observed** on the Bridge (OrigiNT notebook); inferred for the XBridge | devarc and HAL hand-off |

QEMU's XBridge model stores bit 9 and ignores it: clearing it changes no probe (**observed**, IP35 spike). Every
configuration and window read from a little-endian CPU comes back byte-reversed; the ISP12160's ID reads `0x77101612`.
The Bridge's little-endian mode was implemented in `sgi-bridge.c` (QEMU `43e83b091d7`, `8bb8fba0b97`, `3a79d3c0183`,
`3cbbfca1e46`); the XBridge model is a separate file and needs its own change, QEMU item Q2.

### 2.3 PIC

No PIC specification is held, and nothing measured a PIC. What is known:

| Claim | Rating | Source |
|---|---|---|
| The PIC's widget control word has the common system-endianness bit 9, reset `0x0f00320f`; the model stores it | software expectation (public Linux widget header); observed (model) | IP35 spike section 3; Launcher PIC datasheet |
| SGI's Linux 2.4 IOC4 drivers run on a little-endian Itanium behind a PIC and "enable byte swapping in the PIC" | software expectation | Launcher PIC datasheet, lines 451 to 457 |
| The PIC answers a 64-bit read of its identity with the 32-bit register in the high word, and the processor word view at `+4` is an emulator compatibility choice | observed (model); approximation | IP35 spike; Launcher PIC CPU word view amendment |
| An empty PIC configuration slot takes a data bus error in the model | observed (model) | IP35 spike |
| Whether the PIC uses the same bit and the same lane tables as the XBridge for a little-endian host | **unknown** | none |

So a little-endian PIC mode in QEMU would be an **approximation**: the XBridge's tables applied to the PIC because the
PIC descends from it and SGI ran it under little-endian hosts. That is a weaker basis than OrigiNT had, and it is why the
PIC machines are stage 3. The discriminating evidence would be a PIC specification's processor-to-PCI tables, or the
SN2 (Altix) Linux PIC code's choices read for which bits it sets with a little-endian host; the second is public and is
the cheaper first step. On the owner's Origin 350 the question cannot be asked without a little-endian CPU, which is the
blocker in [section 2.1](#2-1-the-cpu).

### 2.4 Bedrock registers

The model gives a little-endian CPU every Bedrock doubleword byte-reversed (`0x6c00112c00000000` against the big-endian
reading `0x2c11006c`: **observed**, IP35 spike). Hardware probably carries a doubleword's value unchanged, since only
narrow accesses depend on byte order (**inferred**, R10000 manual p.104). The model accepts only aligned 64-bit
accesses, plus 32-bit reads of the real-time counter halves (**observed**). The HAL swaps through one constant,
`BedrockRegSwap`, default on, as OrigiNT does with `HubRegSwap`, and the model owner decides the policy (Q3).

## 3. The machine as NT sees it

### 3.1 Memory

| Fact | Rating | Source |
|---|---|---|
| Node 0 RAM starts at physical 0; software bank *n* sits at node offset *n* GiB, eight banks per node | software expectation | QEMU `ip35.rst` "Node memory and the low-memory map", `bedrock.rst` "Memory banks" (Linux SN1 headers) |
| The model's populations: Origin 300 and Fuel 256 MiB at banks 0 and 1 (so `0` to `0x1000_0000` and `0x4000_0000` to `0x5000_0000`); Origin 350 1 GiB at banks 0 and 1; Tezro 1, 1, 0.5, 0.5, 0.5, 0.5 GiB at banks 0 to 5 | approximation (Origin 300, Origin 350), observed logical banks (Fuel, Tezro) | QEMU `ip35.rst`, `ip53.rst` |
| The Bedrock memory configuration register (hub `+0x780008`) resets to zero and no bank answers until firmware writes it | software expectation (register); observed (model policy, documented) | QEMU `bedrock.rst` |
| With it written, RAM at physical 0 and at 6 MiB reads and writes correctly through KSEG0 and KSEG1 from a little-endian CPU | observed (model) | IP35 spike section 2 |
| The PROM's low-memory map: exception handlers at 0, ARCS block at `0x1000`, directory at `0x2000`, KLCONFIG at `0x30000`, first free memory at `0x40000` | software expectation | QEMU `ip35.rst` low-memory table |

NT's three memory rules hold on every IP35 machine (**inferred** from the rows above): RAM at physical 0 and 6 MiB, and
loader structures below 512 MiB, all inside bank 0. KSEG0 reaches the first 512 MiB, which is all of bank 0 on the
Origin 300 and Fuel and half of it on the IP53 machines. Banks above 512 MiB can only be mapped through PTEs; whether
NT 4.0 MIPS uses memory above KSEG0's reach is **unknown** and untested on any of our ports. Stage 1 describes bank 0 only
(256 MiB on the Origin 300), and a later test adds bank 1.

KSEG0 cache algorithm: the stock PROM leaves Config K0 = 5, coherent exclusive on write (**observed**, flash words), and
the kernel copies K0 into every PTE (**observed**, NT kernel). devarc writes the same value. Whether the Bedrock accepts
non-coherent requests is **unknown**, so the port never uses K0 = 3.

### 3.2 Address spaces and devices

| Physical (node 0) | Attribute | How the HAL reaches it | What | Rating |
|---|---|---|---|---|
| `0` to bank 0 end | cached | KSEG0; KSEG1 for uncached | RAM | observed (model) |
| `0x0100_0000 + r` | 1 (I/O) | KX window; wired entry | Bedrock registers: PI0 `+0`, PI1 `+0x200000`, II `+0x400000`, LB `+0x600000`, NI `+0x680000`, crossbar `+0x700000`, MD `+0x780000` | software expectation; observed reach (model) |
| `0x1000_0000` | 0 (Hub special) | KX window | L1 UART, per-CPU LEDs, board identity word at `+0x0400_0000` | established (UART); software expectation |
| `widget << 24` | 1 | KX window; wired entry for device windows | XBridge heads E and F (14, 15), PIC (15) | software expectation; observed reach (model) |

The IP27 conclusions carry over unchanged (**observed** for IP35 by the IP35 spike): KSEG1 is attribute 3, uncached
memory, and never reaches a device; a TLB entry written with `dmtc0` with KX clear can carry attribute 1 and reaches the
Bedrock and the bridges, matching the xkphys read exactly; NT's own PTEs carry attribute 0, which on IP35 reaches the
Hub special space, not I/O. So [OrigiNT section 4.3](origint-nt-platform.md#4-3-reaching-devices) applies: a KX window
for HAL accesses, wired TLB entry 4 for port I/O, and the refill extension for memory-mapped consumers, with the change in
[section 4.3](#4-3-reaching-devices) below.

## 4. The HAL

Everything in [OrigiNT section 4](origint-nt-platform.md#4-the-hal) applies unless this section says otherwise.

### 4.1 Register access

One crate issues every MMIO access. OrigiNT's `ip27hw` already separates the backend (real or recording), the KX window,
the TLB mapper and the Crossbow probe from the Hub and Bridge register names. The IP35 port moves the first group into a
crate both ports use and keeps the register names per platform: a Bedrock accessor (`BedrockRegSwap`), an XBridge
accessor (`XBridgeRegLane`, X6), a PIC accessor, `pci_cfg8/16/32` (`ConfigLane`, X4) and plain device-space accesses
(natural lanes, X2).

### 4.2 Initialisation

Phase 0 is OrigiNT's list with these changes:

1. The **platform configuration data** gains a bridge kind (XBridge or PIC), both head widget numbers, the Bedrock's
   entry widget as the bridge sees it, the IOC3 or IOC4 configuration device, and the populated-slot mask per head
   (OrigiNT's lesson: an empty slot bus-errors and NT turns every bus error into bug check `0xA`).
2. **CPU path.** The R14000 and R16000 report PRId implementation `0x0f` (R12000 `0x0e`), so NT's kernel takes its
   generic R4000 path, not the R10000 one (**observed**, kernel: the only test is `imp == 0x09`). That path seeds
   `KeNumberTbEntries` with 48, installs the `lw` refill template and never writes CP0 register 21, FrameMask
   ([requirements note](../research/nt4-mips-requirements.md) section 1). The HAL therefore sets `KeNumberTbEntries`
   to 64 (R16000: 64 entries, IP35 spike) and **writes FrameMask `0xf000` itself**, as the R10000 path does at kernel
   address `0x1226b8`. Without it NT's PTE software bits 31:30 become physical address bits 37:36 on any entry the
   kernel writes outside the refill (`KeFillEntryTb`), since R10000-family EntryLo carries a wider frame number than
   the R4000 (**inferred**). QEMU implements FrameMask on its R12000, R14000 and R16000 models (**observed**, source);
   on R14000 and R16000 silicon it is **unknown** (no manual held; the NEC VR10000/VR12000 manual covers the R12000).
3. Verify the bridge: identity, `SYS_END` = 0, device swap bits clear; mask and clear every interrupt source the
   firmware may have left armed, including the Bedrock's real-time compare and both pending banks.
4. Calibrate Count against the Bedrock real-time counter (hub `+0x30100`, 1.25 MHz: software expectation) with
   OrigiNT's bracketed method (each Count read between two counter reads, narrowest of eight windows), which measured
   the Origin 200 model to 0.05 percent.
5. Banner on the console UART: HAL name, Bedrock and bridge identities, bridge kind, nasid, CPU slice and the measured
   Count rate.

The R10000 path also selects a different second slot in the kernel's exception-code table (`0xf76dc` against
`0xf76d0`). What that slot handles on the generic path, and whether an R14000 needs the R10000 entry, is **unknown**;
milestone 3 forces a TLB-modification exception and checks it is handled.

### 4.3 Reaching devices

The three mechanisms are OrigiNT's. One part changes: **the refill extension**. OrigiNT replaces the kernel's R10000
refills after comparing their words with build 1381's; on IP35 the kernel installs the generic template instead, which
loads the PTE with `lw` and so sign-extends PTE bit 31 into EntryLo bits 63:32 (**observed**, kernel template at
`0xb1914`). The IP35 port gives the replacement a second expected word list (the generic template) and the same rule:
a PTE carrying the device marker (physical address bit 35, PTE bit 29) has the bit cleared, EntryLo bit 62 set by
`dmtc0` and cache algorithm 2. The marker survives only because the HAL's own FrameMask write leaves EntryLo bit 29
alone, as on IP27. The `KeFillLargeEntryTb` stub and the extended-TLB vector at `0x80000080` are unchanged in purpose;
their word lists are checked again against what the generic path installs.

Device windows: the XBridge has OrigiNT's Bridge device windows (two 2 MiB, six 1 MiB from `+0x200000`, I/O or memory
mode per window: software expectation, QEMU `xbridge.rst`), so the window allocator carries over. A PIC head spans
8 MiB with the same window scheme (observed, IP35 spike), and its second head sits `0x800000` above the first.

### 4.4 Interrupts

The Cause lines and IRQLs are OrigiNT's table with Bedrock sources (software expectation: Linux and OpenBSD IP35
code, observed end to end on the PIC model by the IP35 spike):

| Cause line | Bedrock source | Use | IRQL |
|---|---|---|---|
| IP2 | pending bank 0 (hub `+0x98`) under this CPU's mask 0 | device interrupts | 3 |
| IP3 | pending bank 1 (`+0xa0`) under mask 1 | IPIs (stage 5) | 7 |
| IP4 | real-time compare A (`+0x108`) | fallback clock | 7 |
| IP7 | CP0 Count/Compare | system clock | 7 |

A bridge pin raises a Bedrock level by a write to the node's interrupt-pending-modify register. On the XBridge the
destination registers carry the Bedrock's crossbar widget in bits 51:48 (software expectation; QEMU `ip35.rst`
"Interrupt send"); on the PIC the per-pin destination is a 64-bit address and level (observed, IP35 spike). The HAL
keeps OrigiNT's rule (level = 16 + pin on the first head, + 8 per further head; bus level = pin + 1 for miniports) and
checks the chosen levels against those the stock PROM uses before trusting them.

The Bedrock's entry widget differs by machine: `0xa` on the Origin 300 and Fuel models (approximation for the Origin
300, observed for the Fuel), `0xb` on the `onyx350` profile and unknown on a real Origin 350. Under the stock PROM the
HAL reads what the PROM programmed; under devarc it comes from the platform data, and where that says "unknown" the HAL
derives it from the crossbar's link status as OrigiNT's Crossbow probe does (the Origin 300's XBridge has an internal
crossbar at widget 0: software expectation, QEMU `ip35.rst`).

The IOC3 sources (UARTs, PS/2, Ethernet) are OrigiNT's `SIO_IR` demultiplexer unchanged. The IOC4 has its own
interrupt registers with the serial and PS/2 bits at different positions (QEMU `ioc4.rst`), so a second demultiplexer.

### 4.5 Caches

OrigiNT's code: both ways of every index operation always, no secondary instruction cache, sizes from the firmware's
tree. The R14000 and R16000 use 128-byte secondary lines and 2 to 16 MiB secondary caches (**inferred** from the
catalogue and datasheets; feasibility note section 4). QEMU models no caches, so the cache code is tested on the host
against the recording backend, as before.

### 4.6 DMA

The Bedrock is cache coherent for DMA (software expectation: Linux treats non-coherent IP35 DMA as unsupported), so
OrigiNT's coherent-board path applies. The XBridge's 32-bit direct window maps PCI `0x8000_0000` to `0xffff_ffff` to
system memory (**established**, XBridge spec p.174, 181 to 183), so a page at physical *P* below 2 GiB has PCI address
`0x8000_0000 + P` with the direct-map register as the firmware left it. The PIC's direct-32 swap control has the
opposite sense to the XBridge's in the model (an approximation on its manual page), so the PIC DMA path needs its own
test. Little-endian DMA has never been run on either model.

### 4.7 Restart, RTC, environment and console

| Item | Design |
|---|---|
| Restart | Bedrock local reset: NI port reset bit 2, or local-block soft reset bit 0 (software expectation; both reset the node in the model). The machine comes back big-endian and the harness repeats the start. A firmware request word in local-block scratch 2 (`0x608010`, magic `0x0ead0000` plus a command) exists for the stock PROM; which register the IP35 PROM reads on a warm reset is **unknown**, so the HAL does not rely on it |
| Calendar clock | Origin 300 and Fuel: a 32 KiB M48T35-compatible part on the IOC3 byte bus at `+0x80000`, clock in the top eight bytes, the same code as OrigiNT (an approximation in the model; the real Origin 300 part is unknown and the Fuel board carries a DS1742W). IP53: a DS1744-compatible part at IOC4 BAR0 `+0x80000`, the same top-eight-byte layout (approximation in the model). One routine with a base address. The model starts a blank clock at a 1968 year base (OpenBSD's IP35 rule); NT's two-digit year pivot is OrigiNT's open item |
| Boot variables | the stock PROM keeps its settings in boot flash, not in the clock part's RAM (QEMU `ip35.rst`); the field layout is **unknown**, so the port keeps every NT variable in a small file on the system partition, as OrigiNT does for the variables the IP27 NVRAM lacks |
| Console | Origin 300 and Fuel: IOC3 UART A, OrigiNT's code. IP53: IOC4 UART 0, a 16550-compatible byte window that printed from a little-endian stub (observed, IP35 spike). Never the L1 UART: it carries a framed protocol, raw stores print nothing, and only 64-bit accesses work (observed, IP35 spike) |

### 4.8 SMP (stage 5)

OrigiNT's design, with the Bedrock's four CPU slots per node. The `origin300` machine needs at least two CPUs and
`origin350` four (observed, IP35 spike), so every stage parks the others from the start: devarc reads the Bedrock CPU
number and parks every CPU but slice 0 on a restart block. A restart through Q1 restarts every CPU, so the park must
also be the restart entry's first test. IPIs use bank 1 levels unmasked only on the target CPU.

## 5. Drivers

The shipped NT 4.0 Workstation CD's `MIPS\` directory was listed for this design (ISO 9660 directory listing, no
extraction; **observed**). Its SCSI miniports are `aha154x`, `aha174x`, `aic78xx`, `ami0nt`, `amsint`, `arrow`,
`atapi`, `buslogic`, `cpqarray`, `dac960nt`, `delldsa`, `dptscsi`, `fd16_700`, `ncr53c9x`, `ncrc700`, `ncrc710`,
`oliscsi`, `ql10wnt`, `sparrow` and `symc810`. Its network drivers include `amdpcn`, `dc21x4`, `lance`, `ne2000`,
`sonic`, `netflx` and several ISA cards. Its display drivers are `cirrus`, `jazzg300`, `jazzg364`, `jzvxl484`,
`mga_mil`, `s3`, `tga`, `vga` and `weitekp9`. Nothing on the CD drives an ISP12160, IOC3 or IOC4, BCM5701 or any SGI
graphics.

### 5.1 SCSI

**Stage 1: stock `ql10wnt.sys` with an ISP1040 in head E.** It claims PCI `1077:1020` only, not the ISP12160's `1216`
(observed, IP35 spike: strings and identifier scan), and it ran NT from disk on the Origin 200 model (observed, OrigiNT
notebook). QEMU's `qlogic-isp1040` is a PCI device; whether the Origin 300 machine accepts it at a head E device by
`-device` is **unknown** and is QEMU item Q4. `symc810.sys` with QEMU's 53C810 model is a second stock candidate (not
tried).

**Stages 2 to 4: a new ISP12160 miniport** on `scsiport`, polled at first and then interrupt-driven, both channels.
Sources: QEMU's `qlogic-isp` model and manual page, the public Linux `qla1280` driver (which drives the ISP12160) and the
ISP12160A data sheet in the Library. The QEMU model executes no RISC microcode and accepts a download, so the miniport
runs on the model without firmware; on hardware it would need the ISP12160's microcode, whose redistribution terms are
**unknown**. Rejected: patching `ql10wnt.sys`'s identifier to `1216`. It would load against the model and fail on any
real ISP12160, whose firmware and channel registers differ (inferred), and it edits a Microsoft binary.

### 5.2 Keyboard and mouse

OrigiNT's IOC3 port driver ([OrigiNT 5.2](origint-nt-platform.md#5-2-ioc3-keyboard-and-mouse-new)). The IOC4 model
uses the same PS/2 controller model as its child (QEMU `ioc4.rst`), so the driver takes the register base and the
interrupt bit from its ARC node. Whether real IOC4 PS/2 registers match the IOC3's is **unknown**.

### 5.3 Serial

Stock `serial.sys`, untested, as OrigiNT: both IOC3 and IOC4 UARTs are byte-wide 16550-compatible windows. The HAL
owns the polled console and debug port.

### 5.4 Network

Stage 1: `amdpcn.sys` with QEMU `pcnet`, or `dc21x4.sys` with `tulip`, in head E, as OrigiNT tests them (neither run).
Onboard network is new work in a later stage: an IOC3 Ethernet NDIS miniport (shared with OrigiNT's own later item) for
the XBridge family, a BCM5701 NDIS miniport for the PIC family. Broadcom's 57XX programmer's reference (PG105-R) is in
the Library; QEMU's `bcm570x` model is the test target.

### 5.5 Display

VPro and InfiniteReality are out of reach. The Origin 300 takes QEMU's `VGA` in head E with OrigiNT's `originfb.sys`
(Bochs VBE interface, 800x600 at 16 bits, the two BAR2 writes QEMU wants) unchanged, through the refill extension. The
PIC machines have no usable option slot in the model, so they stay headless (serial console, smoke driver over serial)
until QEMU accepts a card on a PIC head (Q4).

## 6. Firmware

### 6.1 First: devarc

As on IP27, the development-only ARC loader comes first. Its IP35 board layer is new and does more than the IP27 one,
because no PROM has run:

1. Start little-endian from reset (harness: QEMU stopped, `x-cpu-byte-order=little`, resume; Q1).
2. Park every CPU but slice 0 by the Bedrock CPU number.
3. Write the Bedrock memory configuration for the machine's banks (stage 1: bank 0 only), or no RAM answers.
4. Program the bridge: clear device swap bits, then `SYS_END` (X7); assign BARs and device windows; point interrupt
   destinations at the Bedrock.
5. Bring up the console (IOC3 UART A, or IOC4 UART 0 after enabling the IOC4's BAR), then OrigiNT's devarc contract: the
   32-bit little-endian SPB at `0x1000`, configuration tree with the platform data and `SecondaryDcache` node, memory
   descriptors, RAM-disk boot of `osloader`, environment.

The devarc board files and their checks are `devarc/src/board/ip35.rs` (placeholder) beside `ip27.rs`.

### 6.2 Later: the stock PROM and a handover

With Q1, the stock IP35 PROM can run to its menu, load a big-endian stage that writes the handover block, and the
harness restarts the CPUs little-endian at a RAM entry, as OrigiNT section 6.2 describes. This keeps the PROM's memory,
bridge and PCI setup. It is emulator-only, like the IP27 handover.

### 6.3 Last: the PROM clone

The rebuilt IP35 PROM of the [PROM pipeline](prom-rust-pipeline.md) (stock PROM 6.210, 1,476,264 bytes) replaces both,
after the O2's. Its little-endian variant does not by itself make real hardware boot NT: the CPU's byte order on IP35
is decided before any PROM code runs ([section 2.1](#2-1-the-cpu)).

## 7. What QEMU's IP35 models need

Each item is a QEMU change with its own manual page edits and qtests. Ratings are what the change would rest on.

| # | Change | Basis | Rating of the behaviour it adds |
|---|---|---|---|
| Q1 | `x-cpu-byte-order` and `x-restart-entry` on the IP35 machines: find CPUs through the Bedrock nodes, clear `start-powered-off` halts, resync the Bedrock's lines, flush translated blocks | IP27 property; IP35 spike's restart | approximation, not hardware (as on IP27) |
| Q2 | XBridge little-endian system mode behind control bit 9: PIO lanes, configuration space, register slots and DMA placement for a little-endian system | XBridge spec Tables 101 to 132, p.201 | established for the tables read (X1 to X3); approximation for configuration cycles (X4) and register offsets (X6); unknown for 64-bit slots (X5) until the remaining tables are read |
| Q3 | A decision on Bedrock 64-bit registers for a little-endian CPU: value-preserving or byte-reversed | R10000 lane rule | inferred either way; the port works with both |
| Q4 | Option cards: `qlogic-isp1040`, `VGA`, `pcnet`, `tulip` at Origin 300 head E devices 1 and 2; later a usable PCI slot on a PIC head | owner's guide (slots exist); IO9 sits in a PCI slot of the Origin 350 | established for Origin 300 slots; approximation for any PIC slot placement |
| Q5 | PIC little-endian system mode, if adopted | XBridge tables carried over; SN2 Linux PIC usage | approximation, with the discriminating test of section 2.3 named on the page |
| Q6 | Little-endian DMA tests for the XBridge and PIC: ISP queue entries and NIC rings | none yet | unknown until run |

QEMU leads: none of these lands in shoji. The emulator change for the XBridge is the first dependency of stage 1, as the
Bridge change was for OrigiNT.

## 8. Milestones and acceptance tests

Loops and caps are OrigiNT's. Milestone 4 runs before 5 and 6.

| # | Stage | Name | Acceptance | Loop |
|---|---|---|---|---|
| 1 | 1 | Image shape | the HAL builds with `.pdata`; 69 exports equal the shipped set; host unit tests for the Bedrock register layer, interrupt tables, level and vector arithmetic, the generic-template refill word list, the FrameMask write, BCD and year pivot, and cache calls against the recording backend | host |
| 2 | 1 | Start | on `origin300` with Q1 and Q2, devarc starts little-endian from reset, parks CPU 1, writes the memory configuration and prints its banner on IOC3 UART A with Config bit 15 clear; `osloader` prints its banner from the RAM disk | L1 |
| 3 | 1 | Clock, interrupts, restart | the HAL banner prints Bedrock and XBridge identities and a Count rate within 1 percent of the rate measured against the real-time counter; 100 ticks per counter second within 1; FrameMask reads back `0xf000`; a forced TLB-modification exception is handled; boot reaches bug check `0x7B`. `HalReturnToFirmware(Reboot)` brings the machine back big-endian and the harness start repeats; a boot variable written before the restart is read after it | L1, L4 |
| 4 | 1 | Model assumptions | from devarc, no NT, each test written to fail if its assumption is wrong: a non-palindromic pattern at 1, 2, 4 and 8 bytes through an I/O-mode and a memory-mode window; a configuration dword reads `0x10201077` for the head E ISP1040 and `0x000310a9` for the IOC3; an XBridge register read at the slot offset (X6); a bus-master write seen from the CPU through the direct window from a 32-bit slot and from a 64-bit head E slot (X5) | host + guest |
| 5 | 1 | Disk | stock `ql10wnt.sys` boots the cloned install from the head E ISP1040; the OrigiNT smoke driver's sector hash, file CRC, scattered-page read and interrupt counts pass | L1, L2, L3 |
| 6 | 1 | Console, keys, setup, desktop | OrigiNT milestones 6 to 8 on `origin300` with the head E cards: `serial.sys` echo, IOC3 keyboard scancodes, text setup with `vga.sys` and the CD, the logon screen through `originfb.sys`, an ARP exchange through `amdpcn` or `dc21x4` | L3, patched CD |
| 7 | 2 | Onboard SCSI | the new ISP12160 miniport passes milestone 5's smoke tests from head F on `origin300`, then boots NT on `fuel` with no option card; both channels enumerate | L1, L3 |
| 8 | 3 | Origin 350 | with Q1 and Q5, devarc and the HAL on `origin350` print their banners on IOC4 UART 0; milestone 4's tests repeat through the PIC with the IOC4 and ISP12160; an empty-slot probe is skipped by the populated mask; NT boots from the ISP12160 to the logon over serial (headless); `tezro-one-processor` repeats it | L1, L3 |
| 9 | 4 | Origin 3000 | milestones 2, 3 and 5 repeat on a one-node `origin3000` composition with the I-brick's XBridge; the HAL derives the Bedrock's widget and reports it | L1, L3 |
| 10 | 5 | Second CPU | OrigiNT milestone 10 on `origin300` with two CPUs: `KeNumberProcessors` 2, IPIs, TLB shootdown, both CPUs ticking, disk test under load | L3 |

## 9. Risks and unknowns

| # | Item | Rating | Effect | What settles it |
|---|---|---|---|---|
| 1 | Real IP35 hardware has no known route to a little-endian CPU | unknown | the port is emulator-only until settled | the IP35 PROM's `setmodebits` writer and reset path read from the shipped image; an R14000 or R16000 manual stating Config bit 15 access; a hardware test only by proposal to the owner |
| 2 | PIC little-endian lanes, configuration cycles and DMA | unknown | stage 3 rests on an approximation | a PIC specification, or the public SN2 Linux PIC code read for its little-endian settings |
| 3 | XBridge configuration cycles and register offsets for a little-endian system (X4, X6), and 64-bit slot DMA (X5) | unknown / inferred | config reads, HAL init, head E DMA | read Tables 117, 120 to 123 and 128 to 132 as images; milestone 4 |
| 4 | The generic kernel path on R14000 and R16000: FrameMask on silicon, the exception-table slot, `lw` sign extension in `KeFillEntryTb` | unknown | wrong physical addresses or a mishandled exception | milestone 3; R14000 or R16000 documentation |
| 5 | Whether head E accepts option cards in the model | unknown | stage 1 falls back to the ISP12160 miniport first | Q4 |
| 6 | NT 4.0 MIPS above 512 MiB of RAM | unknown | IP53 machines use half their bank 0 | a test describing bank 1 at 1 GiB |
| 7 | ISP12160 microcode for hardware | unknown | the miniport works only on the model | the licence of the public microcode image |
| 8 | Bedrock entry widget on a real Origin 350 | unknown | interrupts and DMA aimed at the wrong widget on hardware | a published Origin 350 PROM trace or inventory |
| 9 | IP35 PROM boot-variable layout in flash | unknown | variables live in a file, not where the PROM keeps them | the PROM clone's reading |

## 10. What is shared and what is new

| Part | Shared with OrigiNT as is | Changed for IP35 | New |
|---|---|---|---|
| Shared HAL base (`hal-common`, `nt-bindings`, toolchain) | all | | |
| Hardware access (`ip27hw`) | backend, recorder, KX window, TLB mapper, rule checks | split into a crate both ports use plus per-platform register names | Bedrock, XBridge and PIC register layers |
| HAL: exports, IRQL tables, clock ISR, caches, DMA adapter, window allocator, IOC3 UART and RTC, restart block SMP | yes | refill extension gains the generic-template word list; interrupt sources; restart register | FrameMask and TLB count writes; IOC4 demultiplexer, UART and RTC base |
| `originfb.sys`, IOC3 keyboard driver | yes | keyboard driver takes an IOC4 base | |
| devarc ARC core | yes | | IP35 board layer (memory configuration, bridge setup, CPU park) |
| Drivers | | | ISP12160 miniport; later IOC3 Ethernet (also wanted by OrigiNT) and BCM5701 NDIS miniports |
| QEMU | Bridge change as the pattern | restart properties extended (Q1) | XBridge and PIC little-endian modes (Q2, Q5); option slots (Q4) |

## 11. Sources and exposure

Read: the [plan](../plan.md); the [OrigiNT](origint-nt-platform.md), [windo2](windo2-nt-platform.md) and [O2
little-endian](o2-little-endian.md) designs; the IP35 and IP27 feasibility notes; the IP35 and Origin 200 spikes; the
[requirements note](../research/nt4-mips-requirements.md); the [OrigiNT notebook](../notebooks/origint.md) and the
shared notebook. QEMU `bee53b3eb8f`: `ip27.rst`, `ip35.rst`, `ip53.rst`, `hardware/{bedrock,xbridge,pic,bridge,ioc4,
qlogic-isp}.rst`, and `sn-machine.c` and `target/mips/cpu-defs.c.inc` for the restart property and FrameMask. The
Launcher PIC datasheet and its CPU word view amendment. The NT 4.0 Workstation CD's `MIPS\` directory listing. The
XBridge spec is cited through the IP35 spike's reading, not re-read here. No IRIX source, restricted software store,
leaked Windows source or Windows Research Kernel was opened. Not verified by any run: everything in sections 4 to 8.
