# The IP35 port: NT 4.0 for MIPS on the Origin 300, Origin 3000 family, Onyx 3000, Fuel, Origin 350, Onyx 350 and Tezro

Status: stage 1 runs on QEMU's `origin300` to the Begin Logon screen, on one or two processors ([IP35 notebook](../notebooks/ip35.md), 2026-11-24). The notebook records no independent review. The Origin 300 HAL, the `ntarc` front-end and `crates/bedrock` exist.
On QEMU's `origin300` NT 4.0 starts through the NT ARC stage, prints the HAL's banner, and reaches STOP 0x7B with `ql10wnt` off, or,
with the held option-slot interrupt change (QEMU an earlier change), boots from an ISP1040 option card to the Begin Logon screen on QEMU's VGA
card, on one or two processors (the second on the other processor interface, section 4.8). The [ip35 notebook](../notebooks/ip35.md) has the
evidence and says what is unverified. Everything else here is still a design: no keyboard (the Origin 300 has no PS/2 ports, section 5.2),
no network driver, no Fuel, Origin 350 or Origin 3000. Differences from this design that the
first runs forced: the stage, not devarc, is the firmware (a RAM disk cannot be loaded, since no RAM answers before the Bedrock's
memory configuration is written, section 6.1); the HAL treats head E as PCI bus 0 and head F, with the IOC3, as PCI bus 1, with one wired
pair for both heads; and Q4 splits into card placement, which the model accepts, and slot interrupts, which are the held change.
The PIC machines (Origin 350, Onyx 350, Tezro) were designed on 2026-11-24 from the reverse-engineering repositories (chips
`2ff3c09d`, sysco `e83d547`) and QEMU's manual pages at `ef0dfe233d2`: sections 2.3, 3.3, 4.9, 5.6, 6.4 and 7.1 cover them, and sections
12 and 13 list the reverse-engineering requests and the owner's decisions. Nothing of them is built or run. The PIC's little-endian
mode rests on an inference from three independent sets of public driver behaviour, not on a specification, and the earlier gate
on it is now a list of what QEMU's PIC must show (section 7.1). It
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
| PIC | Origin 350 (`origin350`), Onyx 350 (`onyx350`), Tezro (`tezro`) | PIC, two PCI-X heads at widget 15 (Tezro two- and four-processor boards: a second PIC at widget 11) | IO9: IOC4 (UARTs, PS/2, ATA, clock), ISP12160, BCM5701 | head 1 devices 1 to 4, and on the Origin 350 and Onyx 350 head 0 device 2 (**inferred**, section 3.3). The spike's refused card sat at device 5, outside the 1 to 4 the PIC model allows (**observed** in the model's source; not re-run) |

## 1. Scope and shape

Stages, in order, each a QEMU boot with an acceptance test ([section 8](#8-milestones-and-acceptance-tests)):

1. **Origin 300, one node, one CPU running NT** (the other parked). The XBridge family comes first because the XBridge
   spec documents a little-endian host mode, the IOC3 is the chip OrigiNT already drives, and head E takes the same
   stock-driver PCI cards OrigiNT uses (ISP1040, VGA, PCnet or Tulip).
2. **Fuel**: the same board family with one processor and no option slots in the model. It needs the onboard ISP12160,
   so it waits for the new SCSI miniport of [section 5.1](#5-1-scsi).
3. **Origin 350, Onyx 350 and Tezro**: PIC, IOC4 and the onboard ISP12160 and BCM5701. Designed in [sections 2.3](#2-3-pic)
   and [3.3](#3-3-the-pic-machines-pci-layout) to [4.9](#4-9-deltas-for-the-pic-machines). The PIC's little-endian behaviour
   is inferred, not specified, so building waits on QEMU showing the points of [section 7.1](#7-1-what-the-pic-model-must-show).
   The Origin 350 and the one-processor Tezro come first; the Tezro's second PIC (widget 11) is the last step.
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
| IOC3 keyboard and mouse port driver | PS/2 on the Fuel's IOC3 and the IOC4 (stage 3); **not the Origin 300**, whose IO-8 has no PS/2 ports ([section 5.2](#5-2-keyboard-and-mouse)) | OrigiNT's, with a second register base |
| OHCI host controller and HID keyboard port driver | the Origin 300's keyboard and mouse (USB on head F device 5) | new, not started |
| `serial.sys` on IOC3 or IOC4 UARTs | serial ports | stock, untested |
| `amdpcn.sys` or `dc21x4.sys` with a NIC in head E | network, stage 1 | stock |
| IOC3 Ethernet and BCM5701 NDIS miniports | onboard network | new, later |
| `originfb.sys` with QEMU's `VGA` in head E | display | OrigiNT's, unchanged |
| NT ARC stage front-end for IP35 (`ntarc/src/ip35.rs`) | firmware stage, in place of devarc | exists for the Origin 300; the PIC family adds rows (section 6.4) |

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

No PIC specification is held. The reverse-engineering repository `chips` has a PIC page (`devices/pic`, commit `2ff3c09d`)
built from the IRIX 6.5.30 IP35 objects, the IP35 and SN2 PROMs and public Linux and OpenBSD code. Its rule is that a
sibling chip's specification never fills a PIC field, so the table below keeps its grades, and the inferences made here by
putting its pieces together are marked as ours. The controls that decide byte placement:

| Control | Where | What software does with it | Rating |
|---|---|---|---|
| System endianness, `sys_end` | Control (`+0x20`) bit 9 | SGI's header names the bit and does not state its sense. IRIX's attach never writes it. The IP35 PROM's bridge check expects Control's top bytes to be `0x0f0032` or `0x0f0042`, which has bit 9 set (**inferred**; the page doubts the check runs on a PIC). The SN2 PROM, whose host is a little-endian Itanium, clears it by read-modify-write (SAL_B `0xffab0d2c`, snprom 10.54) | name **established**; sense "clear = little-endian" **inferred** (above, plus the XBridge spec's Table 42, "1 = big" and reset 1, for the sibling) |
| PIO swap through a device window | Device(n) (`+0x200 + 8n`) bit 13, `dev_swap` | IRIX sets it for a byte-stream window and clears it otherwise; windows are shared only between requests that agree | **established** as software behaviour; effect inferred |
| PIO swap to the PCI memory alias | Control bit 22, `mem_swap` | IRIX sets it for a byte-stream request on the `0x4000_0000` alias and refuses a later request for the other mode | same |
| 32-bit direct DMA swap | Device(n) bit 19, `swap_direct` | big-endian hosts: on for ordinary little-endian cards (IRIX's byte-stream flag, OpenBSD, MIPS Linux), off for IOC3, IOC4 and RAD1; SGI's little-endian Linux asks for it on the IOC4 | **established** as driver behaviour; the lane effect inferred |
| 64-bit direct DMA swap | bit 55 of the DMA address | same convention as bit 19, set by the byte-stream flag | **established** as SGI's declaration |
| Translated-window swap | PCI address bit 29 and the entry | used only when Device bit 19 is set | established as declaration; not used by this port |
| Host-side swap in the Bedrock | none found | the Crosstalk packet names bytes by data section, most significant first, whatever the host; a little-endian system renumbers them in the bridge (Bridge spec, via chips `devices/crosstalk/packets.md`) | **inferred** for the Bedrock: the host switch is the bridge's |

**What the three kinds of host show, together.** No source states the PIC's little-endian behaviour, but three independent
sets of public software, each a working system, agree with one rule:

- big-endian hosts (IRIX, OpenBSD, SGI's MIPS Linux port) turn the swappers on for ordinary little-endian cards and leave
  them off for the IOC3 and IOC4, which number their bytes big-endian across the PCI lanes;
- SGI's Linux 2.4 on a little-endian Itanium behind a PIC, with `sys_end` cleared by the PROM, does the opposite for the one
  device it names: it asks for the swapper on the IOC4 (the `ioc4.c` call and the IDE driver's "enable byte swapping in
  the PIC"), writes the IDE descriptor table big-endian, and asks for no swapper on an ordinary card. The 5.3 kernel drops
  the call and writes neither bit 19 nor bit 55 for any card, so it is silent;
- on that Itanium software reads a PIC's 64-bit register's low word at `+0`, where a big-endian MIPS reads it at `+4`
  (**established** for the SN2 PROM, which depends on it).

**Rule R (inferred).** With `sys_end` clear and every swapper off, the PIC is a plain little-endian PCI bridge to a
little-endian CPU: a byte at address *a* travels on lane *a* mod 4, halfwords and words keep their value, and a 64-bit
register's low word is at `+0`. A swapper reverses the bytes of each 32-bit word. Rule R reproduces every row above in both
byte orders and contradicts none; each source is a driver's behaviour, and the combination is ours. For this port it gives:
`sys_end` clear (last, as X7), Device bits 13 and 19, Control bit 22 and address bit 55 clear for every ordinary card (the
ISP12160, the BCM5701, option cards), and the IOC4's byte registers reached through the mirrored lanes of section 4.9.

**Unknown, and what the design does about it.**

| Unknown | Effect | Design response |
|---|---|---|
| 64-bit data phases under a swapper or `sys_end` (no citable source; the Broadcom guide says the 5701 is internally 64-bit big-endian, established for 32-bit phases only) | rings and descriptors that a device moves as doublewords | the first drivers need none: the IOC4 runs polled with ring DMA off, and the BCM5701 and ISP12160 take 32-bit fields from a plain bus under rule R; section 8 milestone 12 tests it |
| Configuration-cycle lanes for sub-word accesses | `ConfigLane` (X4) | the HAL does 32-bit configuration reads and writes only, as the stock PROM does, and edits sub-word fields by read-modify-write |
| Reset values of every PIC register (only the interrupt enable has a stated one) | `sys_end` at reset | the HAL writes every register it relies on and reads Control back |
| Which mode a head runs in, PCI or PCI-X, and where it is read | the 32-bit direct DMA window does not exist in PCI-X mode (SGI's Linux for the SN2 PIC) | section 4.6 and 3.3; request RE-5 |
| Whether the Bedrock, not only the PIC, has a host-order setting | the whole route | request RE-1 and risk 1; the owner-approved trace of the PROM's mode-bit writer covers the CPU side |

No physical test is proposed. `chips` already records a one-read proposal for the bit 19 sense on an Origin 350 (its
"PIC direct-window lane sense" question); it needs the owner's agreement as a proposal, and the owner's Origin 350 is out of
reach until section 2.1 is settled. QEMU's PIC today stores bit 9 and ignores it (**observed**, QEMU source and manual
page), and its PIO lane rule is the big-endian one, so it cannot yet confirm or refute rule R. Section 7.1 says what it
must show. A little-endian PIC mode in QEMU is an **approximation**: rule R, labelled as such on the page, with the
discriminating test being any PIC specification's processor-to-PCI tables.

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

### 3.3 The PIC machines' PCI layout

Sources are the `chips` pages `devices/pic`, `devices/ioc4`, `questions/ip35-io9-pci-wiring.md`, `questions/tezro-io-topology.md`,
`questions/tezro-ti-bridge.md` and `questions/tezro-widget-11.md` (commit `2ff3c09d`), and QEMU's `pic.rst` and `ip53.rst`.

**The chip.** One PIC is one crossbar widget with two PCI heads: head 0's registers start at widget offset 0 and head 1's at
`+0x80_0000` (**software expectation**: IRIX attach, OpenBSD, SGI's Linux headers). Its identity word at `+0` carries
manufacturer `0x24` in bits 11:1, part in 27:12 (`0xd102`, `0xd112` for the second head by SGI's header, either accepted on
either head by the PROM) and revision in 31:28 (1 to 3 accepted; revision 3 in the one published Origin 350 log:
**observed**). Registers are 64-bit doublewords and the chip does not accept a store of only the low half (SGI's erratum PV854697),
so the HAL touches PIC registers with `ld` and `sd` alone.

**Where the PICs are.** The Origin 350's PIC is at widget 15 in the one published log (**observed**). A Tezro two- or
four-processor board has two PICs, at widgets 11 and 15: the stock PROM walks the crossbar at widget 0 of the node's
XIO port, finds a PIC at both and prints "Found PIC" for each (**established**, public PROM capture, PROM 6.210); every published
inventory lists the same interface board at widgets 11 and 15 (**established**, thirteen records). Whether the second PIC has
its own crossbar, what widget 0's part is on a Tezro and whether a one-processor Tezro has one PIC or two are **unknown**
(RE-12). QEMU fits one PIC at widget 15 on every board but the two- and four-processor Tezro, as a model choice. The stage reads each candidate widget's
identity word and takes only those that answer as a PIC. The Bedrock enters the crossbar at widget `0xa`, or `0xb` on the
captured Onyx 350 (section 4.4).

**One head.** Offsets are from the head's base.

| Item | Layout | Rating |
|---|---|---|
| Configuration, type 0 | `+0x2_0000 + device * 0x1000 + function * 0x100 + register`; device 0 is the PIC itself, so internal slot *n* is configuration device *n* + 1 and four devices answer, 1 to 4. The stock PROM scans windows 0 to 7 and no more | software expectation (IRIX, PROM, OpenBSD, SGI's Linux header) |
| Configuration, type 1 | `+0x2_8000`, bus and device from the selector at `+0xc8` | software expectation |
| Device windows | four per head: 0 and 1 at `+0x20_0000` and `+0x40_0000`, 2 MiB each; 2 and 3 at `+0x60_0000` and `+0x70_0000`, 1 MiB each. Device(n) bit 12 chooses memory or I/O, bits 11:0 are the base in 1 MiB units. I/O BARs are reachable only here | software expectation |
| Memory aliases | `0x4000_0000` and `0x8000_0000` on head 0, `0xc000_0000` and `0x1_0000_0000` on head 1; no I/O alias. On an Itanium node an alias needs a big window; how a Bedrock reaches one is **unknown** (RE-4) | defined by SGI's header, unused by the PROM |
| Direct DMA | PCI `0x8000_0000` to `0xffff_ffff` maps node memory from the direct-map register (`+0x80`: widget in bits 23:20, offset in 16:0); absent in PCI-X mode | software expectation (SGI's Linux, OpenBSD) |
| Interrupts | eight input pins; INTA of device *d* reaches pin *d* - 1, INTB and INTD reach `(d - 1)` xor 4, INTC reaches pin *d* - 1 | established as IRIX and PROM behaviour; the board wiring of INTB to INTD is **unknown** |

The XBridge window allocator carries over with four windows a head instead of eight. Option cards whose BARs do not fit a
window need an alias, so the first option cards are ones with 1 MiB or smaller BARs.

**What sits in the slots.** "pci id" is the configuration device number the PROM prints; OpenBSD's logical device is one lower.

| Machine | Head | Device | Part | Basis |
|---|---|---|---|---|
| Origin 350, Onyx 350, Tezro | 0 | 1 | IOC4 `10a9:100a`, revision `0x53` (`0x4f` in one Tezro capture), pin 0 | **established**: every captured IP53 inventory |
| Origin 350, Onyx 350 | 0 | 2 | nothing listed in seven captures; a USB OHCI adapter in one further Origin 350 PROM capture | established for the captures. That device 2 is a second connector on the IO9's bus is **inferred** |
| Tezro | 0 | 2 | a TI PCI-to-PCI bridge `104c:ac28`, on all five published Tezro listings and no Origin 350 | presence **established**; what is behind it is **unknown** (the tower's audio chip `1412:1724` is **inferred**) |
| all | 0 | 3 | ISP12160 `1077:1216`, revision 6, pin 2 | **established** |
| all | 0 | 4 | BCM5701 `14e4:1645`, PCI revision `0x15` (chip id `0x0105`), pin 3 | **established** for the Origin 350 and Tezro captures; the model reports `0x00` |
| all | 1 | 1 to 4 | the free PCI-X connectors. One Tezro capture with cards fills head 1's devices 1 and 3, and widget 11's 1 and 2. Which device numbers a connector uses on each board is **unknown** (RE-4) | captures: established; wiring unknown |

The Origin 350 guide gives four slots on two buses, two each, with the IO9 in bus 1 slot 1 (007-4566-001 p. 69); the Tezro
tower has four on one processor and eight on two or four (007-4564-001 p. 38 to 39). The IO9's three chips take devices 1, 3 and 4
of a head, so device 2 of that bus is free for a second connector (**inferred**; one capture shows a USB adapter there).

**Behind the TI bridge.** The stock PROM never configures or scans behind it, and its listing of a Tezro shows nothing there
whatever is fitted. IRIX's PCI-to-PCI bridge driver does (secondary bus numbers from 16 up, hardware-graph names `ppb_16`) and
refuses unless the host bus is multi-master, which for a PIC means PCI-X. The HAL reports the bridge as a PCI-to-PCI bridge,
programs nothing behind it and gives NT no secondary bus. So the Tezro tower's onboard audio is out of reach, which is out of
scope already.

**PCI or PCI-X.** The ISP12160's data sheet gives a 66 MHz, 64-bit PCI 2.1 part, so a head carrying it runs conventional PCI
(**inferred**); IRIX's bridge gate implies PCI-X for a head with a bridge behind it (**inferred**). The two guesses are about
different boards. The model's buses are conventional PCI and model no PCI-X mode, so it cannot show the difference (RE-5).

**TLB mapping.** One PIC widget is 16 MiB (two heads of 8 MiB). A wired entry maps two 16 MiB pages and their physical pages
need not be adjacent, so widget 15 as the first page and widget 11 as the second share the one pair the Origin 300's heads
use (**inferred** from how the R4000-family TLB pairs entries; not run). No extra wired entry is needed for either PIC machine.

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
interrupt registers with the serial and PS/2 bits at different positions, so a second demultiplexer. Its serial word
(`+0x8`, enables at `+0x10` set and `+0x18` clear) has one byte per port with the port's own 16550 pass-through at bit 6 of its
byte (`0x40`, `0x4000`, `0x40_0000`, `0x4000_0000`); its other word (`+0xc`, enables `+0x14` and `+0x1c`) has ATA in bits 0
and 1, serial DMA errors in 5:2 and the keyboard and mouse in bit 6 (**established** as SGI's Linux header and IRIX's use;
the pass-through bits' role is OpenBSD's reading confirmed by SGI's field name). Status bits clear by writing a 1, and the
level sources, receive high-water and transmit empty, stay set until serviced, so the handler masks them through the
enable-clear words and does not rely on acknowledging them. Section 4.9 has the PIC side.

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
opposite sense to the XBridge's in the model (an approximation on its manual page); under rule R (section 2.3) the model's
PIC sense, clear leaving bytes alone and set reversing each word, is the one a little-endian host wants, so the PIC DMA
path takes its own test (section 4.9). The PIC has no direct window in PCI-X mode. Little-endian DMA has never been run on
either model.

### 4.7 Restart, RTC, environment and console

| Item | Design |
|---|---|
| Restart | Bedrock local reset: NI port reset bit 2, or local-block soft reset bit 0 (software expectation; both reset the node in the model). The machine comes back big-endian and the harness repeats the start. A firmware request word in local-block scratch 2 (`0x608010`, magic `0x0ead0000` plus a command) exists for the stock PROM; which register the IP35 PROM reads on a warm reset is **unknown**, so the HAL does not rely on it |
| Calendar clock | Origin 300 and Fuel: a 32 KiB M48T35-compatible part on the IOC3 byte bus at `+0x80000`, clock in the top eight bytes, the same code as OrigiNT (an approximation in the model; the real Origin 300 part is unknown and the Fuel board carries a DS1742W). IP53: a DS1744-compatible part at IOC4 BAR0 `+0x80000`, the same top-eight-byte layout (approximation in the model). One routine with a base address. The model starts a blank clock at a 1968 year base (OpenBSD's IP35 rule); NT's two-digit year pivot is OrigiNT's open item |
| Boot variables | the stock PROM keeps its settings in boot flash, not in the clock part's RAM (QEMU `ip35.rst`); the field layout is **unknown**, so the port keeps every NT variable in a small file on the system partition, as OrigiNT does for the variables the IP27 NVRAM lacks |
| Console | Origin 300 and Fuel: IOC3 UART A, OrigiNT's code. IP53: IOC4 UART 0, a 16550-compatible byte window (section 4.9 has the lanes and bring-up; the spike's print from a little-endian stub came from a model with no little-endian PIC mode and is not evidence for hardware). Never the L1 UART: it carries a framed protocol, raw stores print nothing, and only 64-bit accesses work (observed, IP35 spike) |

### 4.8 SMP (stage 5)

**Started** (notebook, 2026-11-24 later): two processors run. The model fits them diagonally, interface 0 slot A and interface 1 slot A (CPU number
registers 0 and 2), not as slots A and B of one interface. A processor learns its position from its own CPU number register; the local register window reaches
the reader's own interface, so IPIs and interrupt masks go through the node-named window (`0x0180_0000 + 0x200000 * interface`). FrameMask is per
processor and is written on each. Device interrupts are enabled for the first processor only.

OrigiNT's design, with the Bedrock's four CPU slots per node. The `origin300` machine needs at least two CPUs and
`origin350` four (observed, IP35 spike), so every stage parks the others from the start: devarc reads the Bedrock CPU
number and parks every CPU but slice 0 on a restart block. A restart through Q1 restarts every CPU, so the park must
also be the restart entry's first test. IPIs use bank 1 levels unmasked only on the target CPU.

### 4.9 Deltas for the PIC machines

Sections 4.1 to 4.8 hold for the Origin 350, Onyx 350 and Tezro except as below. One HAL serves both families, as it does the
Origin 300 and Fuel: the platform block's board kind selects the bridge accessor. The `bridge` crate gains a PIC revision, as the
replan names it.

| Area | Delta | Rating |
|---|---|---|
| Register access | `ld` and `sd` only, at the register's own offset: no 32-bit word view, so X6 does not arise. The identity read masks the doubleword's low 32 bits; QEMU's model answers with the register in the high word today (P2) | software expectation (SGI's erratum; SN2 PROM reads at `+0`) |
| Platform block | a new version and board kind for the IP53 family: the PIC widgets (15, or 11 and 15), a populated-device mask per head, the IOC4's head, device and pin, and the Bedrock's widget. The stage fills it; the HAL never probes | design |
| Bring-up of a head, in order | read the identity and refuse any part but `0xd102` or `0xd112` at revisions 1 to 3; Control: widget number in 3:0, the head's bus number in 55:48, bits 62:61 and 47:40 clear, 31:30 set, 29 set unless revision 1, 21 clear (4 KiB pages, as the PROM leaves them), then **bit 9 clear last**, then read Control back; `+0x108` 0, `+0x110` all ones, `+0x128` 0; direct map `+0x80` offset 0 and the widget field (23:20) set to the Bedrock's widget; response buffers `+0x280` and `+0x288`; on revision 1 only, request timeout `+0x28` = `0x750`; every swap bit clear (Control 22, Device 13 and 19); Device(n) from the window allocator. Every write is 64-bit. The sequence is the union of IRIX's attach and the SN2 PROM's set-up, both written out on the `chips` PIC page; the stock IP35 PROM writes no Device word | software expectation for each write; the order, and bit 9, are ours |
| Interrupts | OrigiNT's rule, one level per pin: 16 + pin on the first head, + 8 per later head, the Tezro's second PIC after the first. Per-pin destination `+0x130 + 8n` and widget `+0x38` bits 51:48 point at the Bedrock; the enable is `+0x108` bit *n*. The IOC4's one pin fans out through a second demultiplexer on its two status words (section 4.4). The format of the destination word (level bits against SGI's vector in 55:48) is RE-11 | pin to level is a choice; the rest software expectation |
| **End-of-dispatch force** | a PIC sends one packet when a pin goes active, not while it stays active, and does not resend. After a level's handlers return, the HAL reads status (`+0x100`) and, if the pin is still active, writes force-with-pin (`+0x1c0 + 8n`). IRIX and SGI's SN2 Linux both do this. QEMU's model keeps a held input as a level source, so a test that skips the force would pass on it and could hang on silicon | **established** as both consumers' behaviour; the chip's behaviour inferred |
| DMA | direct 32-bit window, PCI address `0x8000_0000 + P`, for every page NT can see (RAM at 0 and bank 1 at 1 GiB sit inside the window's 2 GiB), swappers off under rule R, so the XBridge's DMA path carries over with the PIC's registers. Unavailable if a head runs PCI-X (RE-5). Drivers see a plain little-endian bus | rule R inferred; window software expectation |
| Byte lanes for devices | ordinary functions at natural addresses and values (rule R). The IOC4 numbers its bytes big-endian across the lanes, so its byte-wide registers (16550, RTC) sit at `offset xor 3` for a little-endian CPU, as the IOC3's do behind the Bridge (observed) and as SGI's Linux on an Itanium lays the IOC4's UART registers out mirrored against IRIX's. Its 32-bit registers stay at their offsets with their values. One constant, `Ioc4ByteLane`, holds the xor | **inferred**. The spike's plain-offset UART print came from a model with no little-endian PIC mode, so it is not evidence either way (P3) |
| Console | IOC4 UART 0 at BAR0 + `0x380`. With no PROM the HAL gives the IOC4 its BAR in a device window, sets the command register (memory and master; IRIX also sets parity and SERR, `0x146`), then writes the PROM's sequence: `+0x20` 0 then `0xf`, `+0x38` 0, `+0x30` `0x1000f0`, then, as IRIX and SGI's Linux do, serial-mode pin 4 to 0 (RS-232), and programs the divisor. The UART's input clock is 33.33 or 66.67 MHz by board and is not read from a register the sources agree on, so the HAL measures it as SGI's Linux does (external-interrupt toggle against a reference) with the Bedrock real-time counter as the reference. Ring DMA stays off | PROM and Linux sequence: established as code; clock source unknown (RE-10) |
| Calendar clock | a DS1744-class part at BAR0 + `0x80000`, clock in the top eight bytes (`+0x87ff8`), reached through `Ioc4ByteLane`. The HAL probes the layout as the PROM's monitor does (zero to byte `0xb`, `0xff` to byte 6, `0x80` to byte `0xb`; byte 6 reading back `0xff` selects the M48T35 and DS174x map). Year base: IRIX and OpenBSD use 1968 for these bytes and the PROM's monitor 1970; the HAL takes 1968, which agrees with the model | software expectation; the part on a real IO9 is **unknown** (RE-9) |
| Wired entries | one pair covers both PIC widgets (section 3.3) | inferred |
| Behind the TI bridge | not scanned; the bridge is reported and left alone | design |
| CPUs | `origin350` needs four; the first runs park three, as the Origin 300's first runs parked one before section 4.8's second processor started | observed (spike) |

**Bus numbers.** As on the Origin 300, where head E is NT's PCI bus 0 and the IOC3's head F is bus 1, every head is an NT bus:
bus 0 is head 0, which carries the ISP12160 and BCM5701 that miniports must find, and bus 1 is head 1; a Tezro's second PIC is
buses 2 and 3. The IOC4 is on bus 0 but belongs to the HAL and the IOC4 drivers: they map it through `ntglue`'s call, as the
IOC3 drivers do, and no NT driver claims its PCI identity. An empty device answers "no device" from the populated mask,
never by a configuration read.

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
notebook). QEMU's `qlogic-isp1040` at a head E device is accepted (observed, ip35 notebook; the slot interrupts are
the held part of Q4). `symc810.sys` with QEMU's 53C810 model is a second stock candidate (not tried).

**Stages 2 to 4: a new ISP12160 miniport**, `ql12160.sys` (the owner's ruling 2 names it beside `ql10wnt.sys`), on
`scsiport` with two buses, polled at first and then interrupt-driven on pin 2 of its head (section 3.3). Its sources, in
the owner's order (ruling 24):

1. `chips` `devices/isp12160` and `devices/isp1040`: the mailbox opcodes the shipped programs send (abort device `0x16`,
   bus reset `0x18`, selection timeout `0x31`, load and dump RAM), the bus constants and the ISP1040 register map graded
   from Linux's header. **No ISP12160 host register map is held** ("not known" on that page), so a register unit for the part
   is RE-7.
2. OpenBSD's `qlw(4)` and NetBSD's `isp(4)`, both of which list the 12160 and are BSD-licensed: the driver is adapted from
   them with attribution.
3. Linux's `qla1280` for facts only, the ISP12160A data sheet and the QLA12160 guide (Library).
4. What IRIX's shipped controller object and PROM diagnostic do, read through the `chips` pages and never copied.

QEMU's `qlogic-isp` model is a test bench: it executes no RISC microcode and accepts a download, so the miniport runs on the
model without firmware, which a real part cannot do. Where `qlw` and the model disagree the model is checked against `qlw`.
On hardware the chip needs its microcode loaded by the host (IRIX's controller object carries a 27,706-byte image);
its redistribution terms are **unknown** (owner decision 3). The stage's polled initiator (`ntarc/src/isp.rs`, ISP1040
only) moves into a chip crate `isp` that the stage and the miniport share, as `wd33c93` is shared on the Indy, and gains
the 12160 variant. Both channels are probed, targets 0 to 15; which channel serves the internal disks and which the external
connector is **unknown**. Rejected: patching `ql10wnt.sys`'s identifier to `1216`. It would load against the model and fail on any
real ISP12160, whose firmware and channel registers differ (inferred), and it edits a Microsoft binary.

### 5.2 Keyboard and mouse

**The Origin 300's IO-8 has no PS/2 ports** (**observed**: an OpenBSD boot of an Origin 300, via QEMU's IOC3 page), so OrigiNT's IOC3 port driver has
nothing to talk to there: on the model, mapped through PCI bus 1, its reset replies are all zero. The board's keyboard and mouse are USB, on the Lucent OHCI
(`11c1:5802`, two ports) at head F device 5. NT 4.0 has no USB stack, so the Origin 300's input needs a polled OHCI driver presenting a boot-protocol HID
keyboard to the keyboard class driver, shaped like `ioc3kbd` (sources: the OpenHCI 1.0a specification, the Lucent USS-312 data sheet and OpenBSD's `ohci.c` and
`ukbd.c`). Milestone 6's keyboard test moves to that driver on the Origin 300; the Fuel's IOC3 does carry PS/2 and keeps the text below. The IOC3 itself is PCI
bus 1 for NT (head F), so the serial and clock drivers reach it; its interrupt is not routed and the drivers poll.

For the PIC machines, whose IO9 does carry PS/2 (and, with an IOC3 chip backend, the Fuel):

OrigiNT's IOC3 port driver ([OrigiNT 5.2](origint-nt-platform.md#5-2-ioc3-keyboard-and-mouse-new)) with an IOC4 chip
backend in the shared `ps2port` core (placeholder name `ioc4kbd.sys`). IRIX's driver uses the same structure and constants at
`0x200` to `0x210` as its IOC3 code at `0x9c` to `0xac` (control, keyboard and mouse receive, keyboard and mouse transmit;
**established** as code), and OpenBSD shares one header between the two chips, so the register logic is the IOC3's with a new
base. Two differences: the interrupt is bit 6 of the IOC4's other status word, where the IOC3's is a bit of its parent word
(section 4.4), and the base comes from the ARC node's platform data. The words are 32-bit and keep their values on a
little-endian CPU. Which controller port reaches which connector is **unknown**, so the driver does what the stock PROM
does: it sends read-ID (`0xf2`) to both ports and takes the keyboard (`0xfa`, `0xab`, `0x83`) and the mouse (`0xfa`,
`0x00`) wherever they answer, three rounds with a 300 ms wait, and treats silence as absent (**established** for the PROM). Set 2
to set 1 conversion is the `ps2` crate's. QEMU's IOC4 attaches a PS/2 keyboard and mouse to its controller whatever the board
(an approximation), which is what the milestone 11 test types into.

### 5.3 Serial

The Origin 300's IOC3 ports use `ioc3ser.sys`, since stock `serial.sys` cannot address the IOC byte lanes (inferred); the IOC4
needs the same, as its UARTs sit at `offset xor 3` (section 4.9). A polled driver for the IOC4's ports 1 to 3, placeholder
name `ioc4ser.sys`, built as `ioc3ser` is: a 10 ms timer drains the receiver into a ring, and the IOC4's ring DMA is not
used, which also keeps the IOC4's DMA byte order out of the first drivers. The HAL owns port 0 as the console and debug port.
Each port's RS-232 mode is a general-purpose pin (4 to 7 for ports 0 to 3) the driver sets to 0 (**established**, SGI's
Linux and IRIX). The input clock is 33.33 or 66.67 MHz by board (RE-10). Acceptance is replan work area C's: a 4 KiB
pattern both ways at 9600 and 115200 baud on each port.

### 5.4 Network

Stage 1: `amdpcn.sys` with QEMU `pcnet`, or `dc21x4.sys` with `tulip`, in head E, as OrigiNT tests them (neither run).
Onboard network is new work in a later stage: an IOC3 Ethernet NDIS miniport (`ioc3net.sys`, built and run on the Origin 200) for
the XBridge family, and for the PIC family a BCM5701 NDIS 3.0 miniport, placeholder name `bcm5701.sys`, built as `seeq8003` and
`ioc3net` are. The part on the IO9 is `14e4:1645` at PCI revision `0x15` (chip id `0x0105`), on pin 3, in the captured
Origin 350 and Tezro listings (**established**); the model reports revision `0x00`. Its sources, in the owner's order: `chips`
holds the IO9 wiring, the `tg3` driver contract for the sibling BCM5704 and the doorbell-to-completion question (the IRIX driver
programs host coalescing mode `0x402` and a receive tick starting at 28 microseconds), but **no BCM5701 page** (RE-8);
then OpenBSD's `bge(4)`, BSD-licensed, as the skeleton; Linux's `tg3` for facts, Broadcom's programmer's reference
(57XX-PG105-R, in the Library) for registers, and IRIX's Broadcom driver behaviour through `chips`. Facts the driver needs and
the sources give: `tg3` refuses a 5700-to-5704 part without a PCI-X capability even on a conventional bus, so the model must
present one (P8); the chip is internally 64-bit big-endian and its host-swap bits are set by the little-endian-host path of
`bge`, which under rule R is the ordinary one, with the 64-bit-phase question of section 2.3 open. The station address
comes from the chip's NVRAM interface if the model has one and from the registry as `ioc3net`'s does otherwise; IRIX prints
addresses in SGI's `08:00:69` block (**observed**). Acceptance is replan work area C's: ten of ten ICMP echoes each way
through QEMU's user-mode network backend. QEMU's `bcm570x` model is the test target, a bench and not a specification.

### 5.5 Display

VPro and InfiniteReality are out of reach. The Origin 300 takes QEMU's `VGA` in head E with OrigiNT's `originfb.sys`
(Bochs VBE interface, 800x600 at 16 bits, the two BAR2 writes QEMU wants) unchanged, through the refill extension. The
PIC machines stay headless first (serial console, smoke driver over serial). The model's source and qtests place cards at
devices 1 to 4 of both heads, so a VGA in a head 1 device window should work once the PIC's little-endian mode exists: its
1 MiB framebuffer fits a 1 MiB window and its registers another. That has not been launched (P5).

### 5.6 The driver set for the PIC machines

Names are placeholders; naming goes to the owner (decision 2). Each driver's register logic lives in a chip crate tested on the
host against the recording backend, and the driver holds only the NT glue, as in `drivers/README.md`.

| Driver | Drives | NT port | First source after our reverse-engineering repositories | Milestone |
|---|---|---|---|---|
| `ql12160.sys` | ISP12160, both channels | ScsiPort miniport | OpenBSD `qlw(4)`, NetBSD `isp(4)` | 8, 7 |
| `ioc4kbd.sys` | IOC4 keyboard and mouse | keyboard and mouse port driver on `ps2port` | OpenBSD's shared IOC keyboard header; the IOC3 driver | 11 |
| `ioc4ser.sys` | IOC4 UARTs 1 to 3 | serial port driver | the `ioc3ser` driver; SGI's Linux for the IOC4's pins and clock | 11 |
| `bcm5701.sys` | BCM5701 | NDIS 3.0 miniport | OpenBSD `bge(4)`; Broadcom's programmer's reference | 12 |

The IOC4's ATA channel has no driver here: no NT driver exists on the CD (`atapi.sys` is a PC IDE miniport), the model does
not implement ATA, and the ring and descriptor DMA it needs is the part of the IOC4 whose byte order is least understood
(section 2.3). It stays out of scope; owner decision 5 asks whether it stays there.

## 6. Firmware

### 6.1 First: devarc

As on IP27, the development-only ARC loader comes first. Its IP35 board layer is new and does more than the IP27 one,
because no PROM has run. **Status:** on the Origin 300 the NT ARC stage (`ntarc/`, feature `ip35`) did this instead, because
devarc's RAM disk cannot be loaded when no RAM answers before the memory configuration is written; the steps below are the
stage's, minus the RAM disk, and `devarc/src/board/ip35.rs` was never written. Section 6.4 is the stage on the PIC machines.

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

### 6.4 The NT ARC stage on the PIC machines

The stage is `ntarc/src/ip35.rs`, extended, not a second front-end: the Origin 300's constants (heads E and F, the IOC3, the
256 MiB bank, widget `0xa`) become a board table, and the PIC family is one more row, as the maintainer guide asks of every
tool. What the stage does on an Origin 350, Onyx 350 or Tezro, in order:

1. **Start.** The flash image runs little-endian from the reset vector (`x-cpu-byte-order little`, as on the Origin 300), its
   code sits in `.text` behind a two-instruction jump because QEMU patches the PROM's configuration block (bytes `0x60` to
   `0xaf`), and the payload is padded to exactly 1,476,264 bytes (all **observed** on `origin300`; the IP53 machines use the same
   PROM image and start the same way, QEMU `running-ip53.rst`). The model needs four CPUs on the Origin 350, so the stage parks
   the others by their Bedrock CPU number.
2. **Memory.** Write the Bedrock memory configuration before touching RAM. The PROM's decode (`chips`
   `questions/ip35-prom-memory-bank-config.md`) takes four byte lanes of two banks each, enables in bits 1:0 and one size
   code in bits 7:4, with code 5 meaning 1 GiB; bank 0 alone at 1 GiB is therefore `0x51`, where the Origin 300's 256 MiB was `0x31`
   (**inferred** from the decode and the Bedrock page's code list). NT is told about bank 0 and, to stay inside KSEG0, no more than
   its first 512 MiB (section 3.1).
3. **Bridge and console.** For each PIC widget the platform block names: identity check, head bring-up in section 4.9's order,
   BARs from the window allocator, the IOC4's bring-up and polled UART 0 as console. The stage maps the widgets with the one even-odd
   pair of section 3.3.
4. **Disks.** Probe head 0's ISP12160 (both channels, targets 0 to 15) and any ISP1040 option card in a head 1 device, with
   the `isp` crate; INQUIRY and READ CAPACITY as the Origin 300's stage does. The tree gets one adapter node per channel; whether
   NT's `scsi(n)` numbering wants a node per channel is checked at milestone 7 (**unverified**).
5. **Tree and hand-off.** The ARC system node carries the platform block (next version, section 4.9), the `PCI` bus nodes
   scsiport looks for (one per head, in NT's bus numbering), the IOC4's serial port and the memory descriptors. The ARC
   identifier is `SGI-IP35` as on the Origin 300 unless the owner chooses one per board (decision 2). The environment is
   RAM only: the IP35 PROM keeps its own in boot flash. `HalReturnToFirmware` resets the node and the harness repeats the start.

The stage reads each candidate widget's identity word and takes only PICs, so the Tezro's two- and four-processor board needs
no stage change beyond the platform block's list. What the stage cannot do without a real PROM is reproduce whatever the PROM
programs that this design has not found; the stage's bring-up is built from IRIX's attach, the SN2 PROM's set-up and the
stock IP35 PROM's own writes, and the milestone 8 tests are what show it is enough.

## 7. What QEMU's IP35 models need

Each item is a QEMU change with its own manual page edits and qtests. Ratings are what the change would rest on.

| # | Change | Basis | Rating of the behaviour it adds |
|---|---|---|---|
| Q1 | `x-cpu-byte-order` and `x-restart-entry` on the IP35 machines: find CPUs through the Bedrock nodes, clear `start-powered-off` halts, resync the Bedrock's lines, flush translated blocks | IP27 property; IP35 spike's restart | approximation, not hardware (as on IP27) |
| Q2 | XBridge little-endian system mode behind control bit 9: PIO lanes, configuration space, register slots and DMA placement for a little-endian system | XBridge spec Tables 101 to 132, p.201 | established for the tables read (X1 to X3); approximation for configuration cycles (X4) and register offsets (X6); unknown for 64-bit slots (X5) until the remaining tables are read |
| Q3 | A decision on Bedrock 64-bit registers for a little-endian CPU: value-preserving or byte-reversed | R10000 lane rule | inferred either way; the port works with both |
| Q4 | Option cards: `qlogic-isp1040`, `VGA`, `pcnet`, `tulip` at Origin 300 head E devices 1 and 2; on the PIC machines at devices 1 to 4 of head 1 and device 2 of head 0 | owner's guide (slots exist); the PIC model's source and qtests place devices at those numbers; the IO9 takes devices 1, 3 and 4 | established for Origin 300 slots; for the PIC machines the slot numbers are inferred (section 3.3) and no card model has been launched there |
| Q5 | PIC little-endian system mode behind Control bit 9, to rule R of section 2.3: ordinary functions at natural lanes with values kept, a 64-bit register's low word at `+0`, swappers reversing each 32-bit word | the SN2 PROM clears bit 9; IRIX, OpenBSD and SGI's Linux agree with rule R in both byte orders | approximation, labelled so on the PIC page, with the discriminating test (a PIC specification's tables, or one read on silicon) named there |
| Q6 | Little-endian DMA tests for the XBridge and PIC: ISP queue entries and NIC rings | none yet | unknown until run |
| Q7 | IOC4 byte-wide registers (16550, byte bus) mirrored within each word when Control bit 9 is clear; 32-bit registers unchanged | SGI's Linux on an Itanium lays the UART registers out mirrored against IRIX's | inferred; replaces the model's present "self-ordered, address kept" rule for a little-endian host |
| Q8 | BCM5701 at PCI revision `0x15`, chip id `0x0105`, with a PCI-X capability | captured Origin 350 and Tezro listings; `tg3` probe contract | established for the revision; software expectation for the capability |
| Q9 | A configuration-space-only TI PCI-to-PCI bridge `104c:ac28` at head 0 device 2 of the Tezro boards, so the HAL's rule not to scan behind it has something to meet | five Tezro listings, TI's data manual | established for presence; the class code is inferred from TI's manual |
| Q10 | PCI or PCI-X mode of each PIC head reported where software reads it, and no direct 32-bit window in PCI-X mode | SGI's Linux for the SN2 PIC | software expectation; where the chip reports it is RE-5 |

Q1 and Q2 have landed (QEMU `d48d8dabc8b`, an earlier change and 2430) and Q4's card placement on the Origin 300 is accepted; its slot
interrupts are held an earlier change. QEMU leads: none of these lands in shoji. The emulator change for the XBridge was the first
dependency of stage 1, as the Bridge change was for OrigiNT; Q5 and Q7 are the first dependencies of stage 3.

### 7.1 What the PIC model must show

Before shoji builds on QEMU's PIC, each of these has a qtest or a launch on the page that carries its rating. They are what
the design needs of the model, not claims about hardware; every one is an **approximation** or **inferred** and is labelled so.
The model today stores Control bit 9 and ignores it, applies the big-endian lane rule for processor accesses, answers a 64-bit
identity read with the register in the high word and models only conventional PCI (QEMU `pic.rst`, **observed**).

| # | The model must show | Why the design needs it | Test |
|---|---|---|---|
| P1 | with bit 9 clear, 1-, 2- and 4-byte processor accesses to an ordinary function land on lane *a* mod 4 with values kept, through a device window and the alias; with bit 9 set, today's lanes | rule R; every stock-style driver | qtest with the bridge DMA test device, a non-palindromic pattern at each width, both bit values |
| P2 | with bit 9 clear, a 64-bit read of a PIC register returns the numeric doubleword and a 32-bit read at `+0` its low half; no `+4` word view | the HAL's `ld` and `sd` access and the SN2 PROM's use of `+0` | qtest on the identity and Control registers |
| P3 | with bit 9 clear, the IOC4's UART and byte-bus registers answer at `offset xor 3`, its 32-bit registers at their offsets | `Ioc4ByteLane` (Q7) | a qtest writing UART scratch register 7 at both candidate offsets and reading both back |
| P4 | 32-bit configuration reads and writes at natural lanes with bit 9 clear; a sub-word configuration write either works or is refused loudly | the HAL's dword-only rule | qtest |
| P5 | a card model (`qlogic-isp1040`, `VGA`, `tulip`) at head 1 devices 1 to 4 and at head 0 device 2 can be placed from the command line, is found by configuration cycles, reaches its pin (INTA to pin *d* - 1, INTB and INTD to its xor 4) and does DMA through the direct window | option slots, interrupt routing | one launch of `origin350` and one qtest per pin; the spike's refusal reproduced at device 5 and cleared at device 2 |
| P6 | a Tezro two-processor profile with PICs at 11 and 15 starts with the stage reading both identity words | section 3.3 | launch of `tezro-ip53` |
| P7 | an input held active across two handler runs raises one packet, and a force-with-pin write after the handler raises the next | the HAL's end-of-dispatch force | qtest: hold a pin, clear the Bedrock pending bit, observe no packet, force, observe one |
| P8 | the BCM5701 at revision `0x15` with a PCI-X capability, and a device model (Q9) for the bridge | the driver's probe; the HAL's no-scan rule | probe from the stage |
| P9 | little-endian DMA through the direct window with bit 19 clear (bytes kept) and set (each word reversed), for a 32-bit and a REQ64 slot, with an ISP request ring and a BCM5701 ring | rule R's DMA half; Q6 | qtest, then milestones 8 and 12 |
| P10 | the PIC reports its bus mode and the 32-bit direct window refuses in PCI-X mode | RE-5, Q10 | qtest, once RE-5 names the register |

P1 to P5 and P7 must hold before stage 3 starts; the rest before the milestone that uses them. Where the model's answer would pass a
test that real hardware plausibly fails, as with P7's held pin, the test is written to fail the other way too.

## 8. Milestones and acceptance tests

Loops and caps are OrigiNT's. Milestone 4 runs before 5 and 6, and milestone 8's stage tests run before 11 and 12.

| # | Stage | Name | Acceptance | Loop |
|---|---|---|---|---|
| 1 | 1 | Image shape | the HAL builds with `.pdata`; 69 exports equal the shipped set; host unit tests for the Bedrock register layer, interrupt tables, level and vector arithmetic, the generic-template refill word list, the FrameMask write, BCD and year pivot, and cache calls against the recording backend | host |
| 2 | 1 | Start | on `origin300` with Q1 and Q2, devarc starts little-endian from reset, parks CPU 1, writes the memory configuration and prints its banner on IOC3 UART A with Config bit 15 clear; `osloader` prints its banner from the RAM disk | L1 |
| 3 | 1 | Clock, interrupts, restart | the HAL banner prints Bedrock and XBridge identities and a Count rate within 1 percent of the rate measured against the real-time counter; 100 ticks per counter second within 1; FrameMask reads back `0xf000`; a forced TLB-modification exception is handled; boot reaches bug check `0x7B`. `HalReturnToFirmware(Reboot)` brings the machine back big-endian and the harness start repeats; a boot variable written before the restart is read after it | L1, L4 |
| 4 | 1 | Model assumptions | from devarc, no NT, each test written to fail if its assumption is wrong: a non-palindromic pattern at 1, 2, 4 and 8 bytes through an I/O-mode and a memory-mode window; a configuration dword reads `0x10201077` for the head E ISP1040 and `0x000310a9` for the IOC3; an XBridge register read at the slot offset (X6); a bus-master write seen from the CPU through the direct window from a 32-bit slot and from a 64-bit head E slot (X5) | host + guest |
| 5 | 1 | Disk | stock `ql10wnt.sys` boots the cloned install from the head E ISP1040; the OrigiNT smoke driver's sector hash, file CRC, scattered-page read and interrupt counts pass | L1, L2, L3 |
| 6 | 1 | Console, keys, setup, desktop | OrigiNT milestones 6 to 8 on `origin300` with the head E cards: `serial.sys` echo, IOC3 keyboard scancodes, text setup with `vga.sys` and the CD, the logon screen through `originfb.sys`, an ARP exchange through `amdpcn` or `dc21x4` | L3, patched CD |
| 7 | 2 | Onboard SCSI | the new ISP12160 miniport passes milestone 5's smoke tests from head F on `origin300`, then boots NT on `fuel` with no option card; both channels enumerate | L1, L3 |
| 8 | 3 | Origin 350 | with Q5, Q7 and P1 to P5 and P7, the stage and HAL on `origin350` print banners on IOC4 UART 0 with the PIC's identity, revision and head modes. Each test is written to fail if its assumption is wrong, and runs from the stage before NT: a non-palindromic pattern at 1, 2 and 4 bytes through a device window to a head 1 option card and to the IOC4's byte registers at `offset xor 3`; configuration dwords `0x100a10a9` (IOC4), `0x12161077` (ISP12160) and `0x164514e4` (BCM5701) at head 0 devices 1, 3 and 4; a PIC register read with `ld` at its own offset; a bus-master write seen from the CPU through the direct window from the ISP12160 with Device bit 19 clear and with it set; an interrupt from devices 3 and 4 delivered once and, with the pin held, once more only after the force; the free device 2 skipped by the populated mask. Then `ql12160.sys` passes milestone 5's smoke tests and NT boots from it to the logon over serial (headless); `tezro-one-processor` repeats it | host + L1, L3 |
| 9 | 4 | Origin 3000 | milestones 2, 3 and 5 repeat on a one-node `origin3000` composition with the I-brick's XBridge; the HAL derives the Bedrock's widget and reports it | L1, L3 |
| 10 | 5 | Second CPU | OrigiNT milestone 10 on `origin300` with two CPUs: `KeNumberProcessors` 2, IPIs, TLB shootdown, both CPUs ticking, disk test under load | L3 |
| 11 | 3 | IOC4 keys and serial | `ioc4kbd` delivers keyboard scancodes typed into QEMU's IOC4 PS/2 to NT's keyboard class, on either controller port, and a mouse report; `ioc4ser` moves a 4 KiB pattern both ways at 9600 and 115200 baud on each of COM ports for IOC4 ports 1 to 3, with the HAL console still on port 0 | L3 |
| 12 | 3 | BCM5701 and DMA order | `bcm5701.sys` passes ten of ten ICMP echoes each way through the user-mode network backend; the disk and network smoke tests run together under load with every swapper clear; a run with Device bit 19 set on the BCM5701's slot is shown to fail, so rule R's DMA half is tested both ways | L3 |
| 13 | 3 | Tezro, two PICs | `tezro-ip53` with PICs at widgets 11 and 15: the stage finds both, the HAL maps them with one wired pair, an option card in a widget 11 head is found, interrupts arrive from both PICs, and the TI bridge at head 0 device 2 is reported and left unscanned | L1, L3 |


## 9. Risks and unknowns

| # | Item | Rating | Effect | What settles it |
|---|---|---|---|---|
| 1 | Real IP35 hardware has no known route to a little-endian CPU | unknown | the port is emulator-only until settled | the IP35 PROM's `setmodebits` writer and reset path read from the shipped image; an R14000 or R16000 manual stating Config bit 15 access; a hardware test only by proposal to the owner |
| 2 | PIC little-endian lanes, configuration cycles and DMA | inferred (rule R, section 2.3); 64-bit phases and sub-word configuration unknown | stage 3 rests on an approximation | a PIC specification; the SN2 PROM's clear of bit 9 and SGI's Linux are read and give rule R, not a measurement; RE-1 and RE-2 |
| 3 | XBridge configuration cycles and register offsets for a little-endian system (X4, X6), and 64-bit slot DMA (X5) | unknown / inferred | config reads, HAL init, head E DMA | read Tables 117, 120 to 123 and 128 to 132 as images; milestone 4 |
| 4 | The generic kernel path on R14000 and R16000: FrameMask on silicon, the exception-table slot, `lw` sign extension in `KeFillEntryTb` | unknown | wrong physical addresses or a mishandled exception | milestone 3; R14000 or R16000 documentation |
| 5 | Whether head E accepts option cards in the model | observed: accepted (ip35 notebook); the interrupts are held an earlier change | none for stage 1 | Q4 |
| 6 | NT 4.0 MIPS above 512 MiB of RAM | unknown | IP53 machines use half their bank 0 | a test describing bank 1 at 1 GiB |
| 7 | ISP12160 microcode for hardware | unknown | the miniport works only on the model | the licence of the public microcode image; owner decision 3; RE-7 |
| 8 | Bedrock entry widget on a real Origin 350 | unknown | interrupts and DMA aimed at the wrong widget on hardware | a published Origin 350 PROM trace or inventory |
| 9 | IP35 PROM boot-variable layout in flash | unknown | variables live in a file, not where the PROM keeps them | the PROM clone's reading |
| 10 | The IOC4's byte registers and byte bus on a little-endian CPU: `offset xor 3` against the model's plain offset | inferred | the console and clock read garbage or nothing on first run, or work on the model and fail on silicon | P3; RE-3; the model's lane rule is changed (Q7) |
| 11 | A PIC head's mode, PCI or PCI-X, and the missing 32-bit direct window in PCI-X | unknown | DMA fails on a real IO9 though it passes on the model, which has no PCI-X | RE-5; the HAL reads the mode and refuses to start DMA it cannot place |
| 12 | The end-of-dispatch force: the model re-asserts held pins, the chip may not | inferred | a lost interrupt that only silicon shows | P7's test fails the other way too; the HAL always forces |
| 13 | The BCM5701's 64-bit data phases and its quirks at revision `0x15` in PCI-X | unknown | descriptor and ring layout wrong on silicon | RE-8; milestone 12 |
| 14 | What is behind the Tezro's TI bridge, and whether a one-processor Tezro has one PIC or two | unknown | the second PIC and the tower's audio are unreachable or misplaced | RE-12; stage reads identities instead of assuming |
| 15 | The real memory-configuration sequence beyond the one word the model needs (the PROM writes many registers around it) | unknown | the stage's start works on the model and hangs on silicon | RE-13; the stage claims no more than the model |

## 10. What is shared and what is new

| Part | Shared with OrigiNT as is | Changed for IP35 | New |
|---|---|---|---|
| Shared HAL base (`hal-common`, `nt-bindings`, toolchain) | all | | |
| Hardware access (`ip27hw`) | backend, recorder, KX window, TLB mapper, rule checks | split into a crate both ports use plus per-platform register names | Bedrock, XBridge and PIC register layers |
| HAL: exports, IRQL tables, clock ISR, caches, DMA adapter, window allocator, IOC3 UART and RTC, restart block SMP | yes | refill extension gains the generic-template word list; interrupt sources; restart register | FrameMask and TLB count writes; IOC4 demultiplexer, UART and RTC base |
| `originfb.sys`, IOC3 keyboard driver | yes | keyboard driver gains an IOC4 chip backend in `ps2port` | |
| devarc ARC core | yes | | none: the NT ARC stage replaced the board layer (section 6.1) |
| NT ARC stage (`ntarc` `ip35`) | the ARC calls, ECOFF loader, FAT and ISO readers | the Origin 300 constants become a board table | the PIC rows: IOC4 console, PIC bring-up, ISP12160 probe; the `isp` chip crate shared with the miniport |
| Drivers | | | `ql12160.sys`; `ioc4kbd.sys`, `ioc4ser.sys`; later IOC3 Ethernet (also wanted by OrigiNT) and `bcm5701.sys` (section 5.6) |
| QEMU | Bridge change as the pattern | restart properties extended (Q1, landed) | XBridge and PIC little-endian modes (Q2, Q5); IOC4 lanes (Q7); option slots (Q4); the BCM5701's revision and a bridge model (Q8, Q9) |

## 11. Sources and exposure

Read: the [plan](../plan.md); the [OrigiNT](origint-nt-platform.md), [windo2](windo2-nt-platform.md) and [O2
little-endian](o2-little-endian.md) designs; the IP35 and IP27 feasibility notes; the IP35 and Origin 200 spikes; the
[requirements note](../research/nt4-mips-requirements.md); the [OrigiNT notebook](../notebooks/origint.md) and the
shared notebook. QEMU `bee53b3eb8f`: `ip27.rst`, `ip35.rst`, `ip53.rst`, `hardware/{bedrock,xbridge,pic,bridge,ioc4,
qlogic-isp}.rst`, and `sn-machine.c` and `target/mips/cpu-defs.c.inc` for the restart property and FrameMask. The
Launcher PIC datasheet and its CPU word view amendment. The NT 4.0 Workstation CD's `MIPS\` directory listing. The
XBridge spec is cited through the IP35 spike's reading, not re-read here. No IRIX source, restricted software store,
leaked Windows source or Windows Research Kernel was opened. Not verified by any run: everything in sections 4 to 8.

For the PIC machines (2026-11-24) the design also read the reverse-engineering repositories `chips` (`2ff3c09d`) and `sysco`
(`e83d547`), from the host's bare mirrors exported to a scratch directory: in `chips` the pages `devices/{pic,pic1,ioc4,isp12160,
isp1040,bcm5704,ds1744,crosstalk,shub_ii}`, `platforms/sn2/io9-board.md`, `platforms/ip35/{origin300-head-e-option-slots,
prom-console-input,prom-tod-clock}.md` and the questions named in section 3.3 and `ip35-prom-memory-bank-config.md`; QEMU
`ef0dfe233d2`: `pic.rst`, `ip53.rst`, `ioc4.rst`, `running-ip53.rst`, `hw/pci-host/sgi-pic.c` (the reserved-slot mask) and
`tests/qtest/sgi-pic-test.c` (device placement). `sysco` holds the L1 and nothing on the PIC, IOC4 or IO9. The `kudzu`
repository is not mirrored on this host, so what it records about the IRIX Broadcom driver and the IOC clock reaches this design
only through `chips` (RE-8, RE-9). The checkout at the path the task named holds extracted IRIX trees, not the
repositories, and was not opened. Facts are restated in our own words with their `chips` grades, and no decompiled output,
diagnostic table or vendor-internal identifier is reproduced. QEMU was read, not launched: the slot-5 finding comes from the
model's source and qtests.

## 12. Reverse-engineering requests

For the graphics-arch session. Each is a question the design needs answered in `chips` (or `sysco`) before the milestone
named; the route is software unless it says otherwise. Answers should carry the repository's grades.

| # | Ask | Needed by | Route |
|---|---|---|---|
| RE-1 | Does the Bedrock or the crossbar have any host byte-order control, and what route sets the CPU's mode bits on IP35? Read the shipped IP35 PROM's mode-bit writer (`setmodebits`) and the reset path for writes to Config, as the owner's ruling 10 approves | section 2.1, risk 1 | PROM 6.210 and 6.211 |
| RE-2 | State the PIC's `sys_end` in the PIC page: join the SN2 PROM's read-modify-write clear of Control bit 9 (the PIC page's PROM table calls the meaning "not named in the headers read", its register unit names it `sys_end`), IRIX's never writing it, and the IP35 PROM's check expecting it set. Search the SN2 PROM, its SAL runtime and SGI's 2.4 Linux for any set of Device bits 19 or 13 or Control bit 22 on a little-endian host, and list what each driver class asked of `endian_set` there | rule R, section 2.3 | SN2 PROM, SGI Linux 2.4 and 5.3 |
| RE-3 | The IOC4 on a little-endian host: the mirrored offsets of the 16550 registers in SGI's Linux layout against IRIX's, the byte-bus (clock) accessors on Itanium, the ATA task-file lane on a little-endian host, and whether any IOC4 register is lane-dependent besides the UARTs | `Ioc4ByteLane`, Q7, milestones 8 and 11 | SGI Linux 5.3 and 2.4 IOC4 and IDE drivers |
| RE-4 | The PIC machines' connector map: which device numbers the option connectors use on each head of the Origin 350, Onyx 350 and each Tezro board, with the riser and interface board; and how a Bedrock reaches a PIC's `0x4000_0000` and `0xc000_0000` aliases (an Itanium node needs a big window) | section 3.3, option cards | guides 007-4566-001 and 007-4564-001 drawings, captures, the IP35 kernel's window mapper |
| RE-5 | Which PCI mode each PIC head runs on the IO9, the Tezro and the Onyx 350, and where software reads it (Control bits 5:4 are read as a speed field with unstated codes; the widget status register) | section 3.3, P10, risk 11 | IRIX bus-info routines, PROM output |
| RE-6 | The direct-map register values IRIX and the IP35 PROM write for node 0 (widget and offset fields), the 64-bit direct attribute bits IRIX sets on an IP53 and what each means (barrier, virtual channel, prefetch, swap) | section 4.9 DMA | IRIX's PCI bridge driver, the PROM |
| RE-7 | An `isp12160` host-register unit: the banked register map, the request and response queue entry formats, the init-control block, mailbox operands for load RAM, execute firmware and initialise, taken from `qlw`, `isp`, `qla1280` and IRIX's controller object, plus the licence terms of the public microcode image | `ql12160.sys`, owner decision 3 | OpenBSD `qlw`, NetBSD `isp`, Linux firmware licence |
| RE-8 | A BCM5701 page: ids and the B5 revision, the NVRAM and station-address route on the IO9, the PHY at MII address 1, what IRIX's driver programs (mode and swap words, coalescing, rings) in our own words, and the PCI-X quirks at revision `0x15` | `bcm5701.sys`, risk 13 | Broadcom PG105, `tg3`, `bge`, IRIX's Broadcom driver |
| RE-9 | The IO9 and Tezro NVRAM and clock: the part, its map (probe layout 1 or 2), the byte lanes, and the year base IRIX and the PROM's monitor use (1968 against 1970) | section 4.9 clock | IRIX clock code, PROM monitor, guide 007-4660 |
| RE-10 | How the IOC4's UART input clock is chosen on the Origin 350, Onyx 350 and Tezro (33.33 or 66.67 MHz), and whether `+0x24` bits 3:0 or the PIC's speed field tell software | console divisor | IRIX's IOC4 serial driver, SGI Linux |
| RE-11 | What a PIC pin's destination word holds for a Bedrock target as IRIX writes it on IP53: the level, vector and widget fields (the model uses level in bits 63:48; SGI's Linux puts the vector in 55:48), and the pin to Bedrock level rule | section 4.4 and 4.9 | IRIX's PCI bridge and interrupt-connect code |
| RE-12 | Tezro widgets: widget 0's part, the second PIC's part and crossbar, a one-processor board's PIC count, and what the TI bridge carries | section 3.3, milestone 13 | PROM walk, captures, an `/hw` listing |
| RE-13 | The shortest memory-configuration sequence that makes bank 0 answer on an IP53 node, and every register the PROM writes around the word (`+0x780008`) before RAM is used, with the timing question the Bedrock page already carries | section 6.4, risk 15 | PROM 6.210 reset path |
| RE-14 | Page hygiene: the IOC4 page says no OpenBSD or NetBSD IOC4 driver exists and cites OpenBSD's `iof` files for IOC4 behaviour; list exactly which OpenBSD files drive the IOC4 so the driver's reading list is right | section 5.6 | the OpenBSD tree |

## 13. Decisions only the owner can make

Naming goes to the owner always. Where the design had to pick, the pick is the lean; none is applied to anything but this text.

1. **Build stage 3 on rule R?** The PIC machines' little-endian behaviour is inferred from public driver behaviour and cannot
   be tested on silicon. Lean: build it in QEMU as a labelled approximation and call the machines emulator-only, as Octane's
   alias is (ruling 15), until RE-1 and RE-2 or a specification change the rating. The alternative is to wait.
2. **Names.** Crates: a PIC revision inside `bridge` (the replan's wording) or a crate `pic`; `ioc4`, `isp` and `bcm5701`.
   Drivers: `ioc4kbd.sys`, `ioc4ser.sys`, `bcm5701.sys` beside `ql12160.sys` (ruling 2). ARC identifier: `SGI-IP35` shared with the
   Origin 300 as today, or one per board, `SGI-IP53` and `SGI-IP59` (ruling 3 says one per board). Lean: `ioc4`, `isp`, `bcm5701`,
   a `pic` revision inside `bridge`, and one identifier per board.
3. **ISP12160 microcode on hardware.** The model needs none. Options: load it at run time from the user's own IRIX media (the
   pattern of ruling 21), from a redistributable image if RE-7 finds the licence allows it, or leave the miniport
   model-only. Lean: run-time loading from the user's media, and say so in the miniport's notes.
4. **Order within stage 3.** Origin 350 and one-processor Tezro first, the two-PIC Tezro last, the Onyx 350 following the Origin 350.
5. **Does the IOC4's ATA channel stay out?** It needs a driver that does not exist on the CD, a model that does not implement
   it and the IOC4's descriptor DMA, whose byte order is the least settled. Lean: out, until a disk or DVD on that channel
   is wanted.
6. **PCI-X.** Accept a conventional-PCI-only first pass (the model has no PCI-X) with the HAL refusing DMA it cannot place, or
   require RE-5 first. Lean: the first.
7. **A physical read.** `chips` records a one-read test of Device bit 19 on the Origin 350. This design proposes none; the
   rules need your agreement to any proposal, and rule R does not depend on it for the model.
8. **One HAL or two.** The design makes one HAL for the XBridge and PIC families, selected by the platform block, as the
   replan's `hal-ip35` implies. Lean: one; say so if you want a separate HAL per board.

