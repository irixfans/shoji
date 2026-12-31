# The IP35 port: NT 4.0 for MIPS on the Origin 300, Origin 3000 family, Onyx 3000, Fuel, Origin 350, Onyx 350 and Tezro

How the Origin 300's chain-loaded route extends to the Fuel, Origin 350, Tezro and Onyx 350, with the first proof for each, is in [ip35-family](ip35-family.md).

Firmware route ([authentic-firmware, section 1.2](authentic-firmware.md#12-the-near-term-rung-chain-loading-from-the-stock-prom) and [chain-load](chain-load.md)): SGI's **stock PROM plus our chain loader** is what the boot checks run. **Devarc at the reset vector** was the proving path for the first runs and is being retired. A **rebuilt PROM** comes later (section 6.3).

Status, from the [Origin 300](../status/ip35-origin-300.md), [Fuel](../status/ip35-fuel.md), [Origin 350](../status/ip35-origin-350.md), [Tezro](../status/ip35-tezro.md) and [Onyx 350](../status/ip35-onyx-350.md) status pages and the [IP35 notebook](../notebooks/ip35.md), as of the notebook's 2026-11-30 entries. Every result is from QEMU's models; nothing has run on a real machine. The notebook records no independent review of the early runs and says what is unverified.

- **Origin 300.** A logged-in NT desktop on two processors from the stock PROM 6.210 (`origin300-prom-desktop`, 2026-11-28), with keyboard and mouse over USB (`origin300-usb`). The disk is an ISP1040 option card in head E, which needs the option-slot interrupt change (QEMU commit `2b494d60f2a`, landed on `sgi-origami` as `2b494d60f2a`). NT hands the machine back to IRIX and boots again, once (`origin300-return`, 2026-11-29).
- **Fuel and Tezro.** A logged-in desktop on one processor each (`fuel-prom-desktop`, `tezro-prom-desktop`, 2026-11-28). The Tezro's second PIC is on main and no boot has used it.
- **Origin 350.** A desktop on one processor (`origin350-prom-desktop`, 2026-11-28). The four-processor check and the network check do not pass. The 2026-11-30 notebook entries find parked processors overwriting the stage's tree (fixed in the stage) and the stage finding no disk on QEMU `811656ae350`, whose DMA words arrive exchanged.
- **Onyx 350, Origin 3000 and Onyx 3000.** Design only. No network driver works on any machine.

Differences from this design that the first runs forced: the stage, not devarc, is the firmware (a RAM disk cannot be loaded, since no RAM answers before the Bedrock's memory configuration is written, section 6.1); the HAL treats head E as PCI bus 0 and head F, with the IOC3, as PCI bus 1, with one wired pair for both heads; and Q4 splits into card placement, which the model accepts, and slot interrupts, which commit `2b494d60f2a` landed.

The PIC machines (Origin 350, Onyx 350, Tezro) were designed on 2026-11-24 from the reverse-engineering repositories (chips `5be6baeb`, sysco `e83d547`) and QEMU's manual pages at `ef0dfe233d2`: sections 2.3, 3.3, 4.9, 5.6, 6.4 and 7.1 cover them, and sections 12 and 13 list the reverse-engineering requests and the owner's decisions. The answers to requests RE-1 to RE-14 (2026-11-25, all reviewed) are folded in below, replacing the claims they corrected: the PIC slots, Tezro widgets and memory bring-up at chips `69a99653`; the PIC's `sys_end`, bus mode, direct map and interrupt destinations at `3381d666`; the IOC4, ISP12160 and BCM5701 pages at `5577ffe4`; the USB OHCI controller at `0b4d0baf`; and the reset mode bits at `348a7751`. The PIC's little-endian mode still rests on an inference from three independent sets of public driver behaviour, not on a specification. The owner decided to build on it as an approximation, with the reverse engineering that could confirm it to follow as soon as possible (section 13); what QEMU's PIC must show is the list in section 7.1.

This is the IP35 counterpart of the [OrigiNT design](origint-nt-platform.md) and follows it in structure; where a part is unchanged it says so and links there rather than repeating it. The port lives in the shoji repository. The platform identifier is the one name still a proposal (section 13).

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
| PIC | Origin 350 (`origin350`), Onyx 350 (`onyx350`), Tezro (`tezro`) | PIC, two PCI-X heads at widget 15 (Tezro two- and four-processor boards: a second PIC at widget 11) | IO9: IOC4 (UARTs, PS/2, ATA, clock), ISP12160, BCM5701 | head 1 devices 1 to 4 (head 1 device 2 is a card slot on the Origin 350: **inferred**), and on the Origin 350 and Onyx 350 head 0 device 2 (**inferred**, section 3.3). The spike's refused card sat at device 5, outside the 1 to 4 the PIC model allows (**observed** in the model's source; not re-run) |

## 1. Scope and shape

Stages, in order, each a QEMU boot with an acceptance test ([section 8](#8-milestones-and-acceptance-tests)):

1. **Origin 300, one node, one CPU running NT** (the other parked). The XBridge family comes first because the XBridge
   spec documents a little-endian host mode, the IOC3 is the chip OrigiNT already drives, and head E takes the same
   stock-driver PCI cards OrigiNT uses (ISP1040, VGA, PCnet or Tulip).
2. **Fuel**: the same board family with one processor and no option slots in the model. It needs the onboard ISP12160,
   and its miniport is `ql12160.sys` ([section 5.1](#5-1-scsi)).
3. **Origin 350, Onyx 350 and Tezro**: PIC, IOC4 and the onboard ISP12160 and BCM5701. Designed in [sections 2.3](#2-3-pic)
   and [3.3](#3-3-the-pic-machines-pci-layout) to [4.9](#4-9-deltas-for-the-pic-machines). The PIC's little-endian behaviour
   is inferred, not specified. The owner has decided to build on it now as an approximation (section 13), so the stage starts
   without waiting, and the points of [section 7.1](#7-1-what-the-pic-model-must-show) are what QEMU must show before the milestone 8
   tests can pass. The Origin 350 and the one-processor Tezro come first; the Tezro's second PIC (widget 11) is the last step.
4. **Origin 3000 and Onyx 3000 node 0**: a C-brick cabled to an I-brick's XBridge. Same chips as stage 1, different
   widget numbering.
5. **Two or more CPUs of one node.**

Out of scope: more than one node, NUMAlink and routers, VPro (Odyssey) and InfiniteReality graphics, IOC4 ATA (open: decision 5),
USB beyond the Origin 300's input,
audio, the L1 as a console, power management and real hardware. The owner's Origin 350 is a later concern; the
byte-order question that decides it is in [section 2.1](#2-1-the-cpu).

| Piece | Role | Stock, adapted or new |
|---|---|---|
| HAL (`hal.dll`) | the 69 HAL exports, R14000 and R16000 caches, Bedrock interrupts and clock, XBridge and PIC PCI, restart, RTC | new, mostly OrigiNT's code over a Bedrock register layer |
| `ql10wnt.sys` over `scsiport.sys` with an ISP1040 card in head E | SCSI, stage 1 | stock |
| ISP12160 SCSI miniport (`ql12160.sys`) | onboard SCSI, stages 2 to 4 | new |
| IOC3 keyboard and mouse port driver | PS/2 on the Fuel's IOC3 and the IOC4 (stage 3); **not the Origin 300**, whose IO-8 has no PS/2 ports ([section 5.2](#5-2-keyboard-and-mouse)) | OrigiNT's, with a second register base |
| OHCI host controller and HID keyboard port driver | the Origin 300's keyboard and mouse (USB on head F device 5) | `usbohci.sys`; logs on and clicks on `origin300` (`origin300-usb`) |
| `serial.sys` on IOC3 or IOC4 UARTs | serial ports | stock, untested |
| `amdpcn.sys` or `dc21x4.sys` with a NIC in head E | network, stage 1 | stock |
| IOC3 Ethernet and BCM5701 NDIS miniports (`ioc3net.sys`, `bcm570x.sys`) | onboard network | new; `bcm570x.sys` does not pass its network check yet (Origin 350 status) |
| `originfb.sys` with QEMU's `VGA` in head E | display | OrigiNT's, unchanged |
| NT ARC stage front-end for IP35 (`devarc/src/ip35.rs`) | firmware stage, in place of devarc | exists for the Origin 300; the PIC family adds rows (section 6.4) |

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
| The processor latches Config bits 24:0 from the system interface at a power-on or cold reset, and a soft reset keeps them | established (R10000 manual) | chips `platforms/ip35/reset-mode-bits.md` |
| The mode word's home is the 80-byte configuration record at flash `0x60`, word at `0x64`; the only writers found are the flash programmers: the IP35 PROM's `setmodebits` command takes a raw hexadecimal word from a prompt, stores it unmasked, and reflashes the node, and nothing writes a Bedrock register to apply it. The field prompts never touch bit 15 | established (PROM 6.210 and 6.211 read in full) | chips `platforms/ip35/reset-mode-bits.md` |
| The Bedrock replays the flash word onto the processor interface at each cold reset | **inferred** (no register names a mode word; a board strap that overrode the flash word is not excluded) | chips `platforms/ip35/reset-mode-bits.md` |
| The Bedrock or the crossbar has no host byte-order control (RE-1): a name search of the shipped Bedrock headers finds no endian, swap or lane field, and the crossbar names bytes by data section whatever the host. An unnamed control stays **unknown** | established for the names searched | chips `platforms/ip35/reset-mode-bits.md` |
| SGI never ran an IP27 or IP35 machine little-endian, as far as anything held shows: every mode-word row and every PROM image is big-endian, and no PROM tests Config bit 15 | established as an absence in what is held | chips `platforms/ip35/reset-mode-bits.md`, `software/firmware/byte-order.md` |

So on real IP35 hardware a route exists in principle but is unproven. A node flashed through the stock PROM's raw-entry prompt with
bit 15 clear would come up little-endian at the next cold reset if the Bedrock replays the flash word, and the stock PROM, which
is big-endian code, could not then run on it; only a little-endian PROM of our own (section 6.3) could. If the bits are strapped
the stock PROM reports progress code `0xb4` and disables the processor. No source decides between the two, which is why section 9 risk 1 stays
open and no hardware test is proposed. The emulator gets a little-endian CPU through a property that is not hardware.

**QEMU's property now reaches IP35.** `x-cpu-byte-order` and `x-restart-entry` (manual page "Changing the processors' byte order" on the IP27 page) restart every CPU in the chosen order, optionally at a RAM entry, keeping the Hub or Bedrock, the bridges and RAM. At `bee53b3eb8f` the setter found its CPUs through the IP27 node array and refused on every IP35 machine (**observed**, source). The IP35 spike's own property showed what an IP35 version needs (**observed**): the Bedrock's CPUs are created with `start-powered-off`, which re-halts each CPU on every reset, so the restart clears the halt, and the Bedrock's lines need the resync the Hub gets. That extension is QEMU item Q1 ([section 7](#7-what-qemu-s-ip35-models-need)), landed. It is an **approximation** for the same reason as on IP27: hardware latches the mode bits only on a reset that restarts more than the processors.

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

At the spike QEMU's XBridge model stored bit 9 and ignored it: clearing it changed no probe (**observed**, IP35 spike). Every
configuration and window read from a little-endian CPU comes back byte-reversed; the ISP12160's ID reads `0x77101612`.
The Bridge's little-endian mode was implemented in `sgi-bridge.c` (QEMU `43e83b091d7`, `8bb8fba0b97`, `3a79d3c0183`,
`3cbbfca1e46`); the XBridge model is a separate file and needed its own change, QEMU item Q2 (landed, section 7).

### 2.3 PIC

No PIC specification is held. The reverse-engineering repository `chips` has a PIC page (`devices/pic`, commit `5be6baeb`)
built from the IRIX 6.5.30 IP35 objects, the IP35 and SN2 PROMs and public Linux and OpenBSD code. Its rule is that a
sibling chip's specification never fills a PIC field, so the table below keeps its grades, and the inferences made here by
putting its pieces together are marked as ours. The controls that decide byte placement:

| Control | Where | What software does with it | Rating |
|---|---|---|---|
| System endianness, `sys_end` | Control (`+0x20`) bit 9 | SGI's header names the bit and does not state its sense. IRIX's attach never writes it. The IP35 PROM **sets** it: its crossbar-port attach stores `0x0f003200` with the widget number in the low bits to Control for every port widget (a part `0xd100` also gets a second copy at `+0x800024`), and its `bridge_sanity` then compares Control's top bytes with that value or `0x0f004200`, a check that runs for a PIC on the widget-init path and compares against the value the PROM just stored, so it says nothing about the chip's reset state. The SN2 PROM, whose host is a little-endian Itanium, clears it by read-modify-write (SAL_B `0xffab0d2c`, snprom 10.54) | name **established**; the PROMs' behaviour established as code; sense "clear = little-endian" **inferred** (the two firmwares do opposite things to the bit, plus the XBridge spec's Table 42, "1 = big" and reset 1, for the sibling) |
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
| Which mode a head runs in, PCI or PCI-X | the 32-bit direct DMA window does not exist in PCI-X mode (SGI's Linux for the SN2 PIC) | answered (RE-5): widget status `+0x08` bit 33, 1 = PCI-X, read at attach by IRIX and the SN2 PROM; the speed is Control bits 5:4. The IO9's bus is conventional PCI at 66 MHz in the one capture that prints it (**observed**); a bus holding only PCI-X cards runs PCI-X at 100 MHz. The HAL reads bit 33 of each head (section 4.6, decision 6) |
| Whether the Bedrock, not only the PIC, has a host-order setting | the whole route | no control found by name in the Bedrock headers (RE-1, section 2.1); an unnamed one stays unknown, and risk 1 |

No physical test is proposed. `chips` already records a one-read proposal for the bit 19 sense on an Origin 350 (its
"PIC direct-window lane sense" question); it needs the owner's agreement as a proposal, and the owner's Origin 350 is out of
reach until section 2.1 is settled. QEMU's PIC at `ef0dfe233d2` stored bit 9, ignored it and used the big-endian PIO lane rule. A little-endian PIC change (`533beeb4c28`) and a reversed 32-bit direct DMA sense (`44c1ecee00d`) are in the bench QEMU `811656ae350` (notebook, 2026-11-30), and the model does not read control bit 9 for DMA, an approximation on its page, so it cannot yet confirm or refute rule R. Section 7.1 says what it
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
NT 4.0 MIPS uses memory above KSEG0's reach is **unknown** and untested on any of our ports. The stand-alone stage runs from bank 0, then sizes all eight banks and
describes them up to 4080 MiB in all, wherever they sit; from 4092 MiB on NT's own nonpaged pool sizing stops it. On a machine
with 8176 MiB or more to give it also names the RAM that follows, up to 8188 MiB in all, on the system node. In phase 0 the HAL, before
the kernel reads `NonPagedPoolSize` from the loaded hive's current control set (`Select\Current`), sets 48 MiB over a 0 and adds
those pages to the loader's last free descriptor; phase 1 puts the 0 back. It adds nothing in text-mode Setup, without the value,
or with a user's own value outside 256 KiB to 96 MiB (`ip35/hal/src/ramgrow.rs`). When the
crash dump would be between 1 and 2 GiB it leaves out up to 4 MiB at the top, so that the dump has no partial last 4 MiB, which NT's
`savedump.exe` would lose. A dump of 2 GiB or more never reaches `savedump.exe`, because NT's kernel refuses it (**observed**, notebook,
2026-12-30), so nothing is left out for one.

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
`questions/tezro-ti-bridge.md` and `questions/tezro-widget-11.md` (commit `5be6baeb`), then `platforms/ip35/pic-option-connector-map.md`,
`tezro-widgets.md` and `pic-alias-big-window.md` and the PIC page's bus-mode section (`69a99653` and `3381d666`), and QEMU's `pic.rst` and `ip53.rst`.

**The chip.** One PIC is one crossbar widget with two PCI heads: head 0's registers start at widget offset 0 and head 1's at
`+0x80_0000` (**software expectation**: IRIX attach, OpenBSD, SGI's Linux headers). Its identity word at `+0` carries
manufacturer `0x24` in bits 11:1, part in 27:12 (`0xd102`, `0xd112` for the second head by SGI's header, either accepted on
either head by the PROM) and revision in 31:28 (1 to 3 accepted; revision 3 in the one published Origin 350 log:
**observed**). Registers are 64-bit doublewords and the chip does not accept a store of only the low half (SGI's erratum PV854697),
so the HAL touches PIC registers with `ld` and `sd` alone.

**Where the PICs are.** The Origin 350's PIC is at widget 15 in the one published log (**observed**). A Tezro two- or
four-processor board has two PICs, at widgets 11 and 15: the stock PROM walks the crossbar at widget 0 of the node's
XIO port, finds a PIC at both and prints "Found PIC" for each (**established**, public PROM capture, PROM 6.210); every published
inventory lists the same interface board at widgets 11 and 15 (**established**, thirteen records). RE-12 narrowed the rest. The
second PIC's part is a PIC (`0xd102` or `0xd112`, which the PROM cannot tell apart; **established** that it is one), and it probably
has its own crossbar behind link 11 that the host never addresses as a widget 0 (**inferred**). Widget 0's part on a Tezro is **unknown**
among `0x0000`, `0xd000` and `0xd100`, with `0xd100` the supported reading (**inferred**): a PIC is itself a multi-port crossbar, so a separate
classic crossbar chip ahead of it is unlikely. A one-processor Tezro has one PIC at widget 15 (**inferred**: its two buses fit one PIC's two heads, and the
rackmount Tezro draws one PIC; no one-processor inventory was found). Widget 12 is the graphics board in all thirteen records, and widget 13 a video board in two;
widgets 8, 9, 10 (the Bedrock) and 14 are never listed. QEMU fits one PIC at widget 15 on every board but the two- and four-processor Tezro, as a model choice. The stage reads each candidate widget's
identity word and takes only those that answer as a PIC. The Bedrock enters the crossbar at widget `0xa`, or `0xb` on the
captured Onyx 350 (section 4.4).

**One head.** Offsets are from the head's base.

| Item | Layout | Rating |
|---|---|---|
| Configuration, type 0 | `+0x2_0000 + device * 0x1000 + function * 0x100 + register`; device 0 is the PIC itself, so internal slot *n* is configuration device *n* + 1 and four devices answer, 1 to 4. The stock PROM scans windows 0 to 7 and no more | software expectation (IRIX, PROM, OpenBSD, SGI's Linux header) |
| Configuration, type 1 | `+0x2_8000`, bus and device from the selector at `+0xc8` | software expectation |
| Device windows | four per head: 0 and 1 at `+0x20_0000` and `+0x40_0000`, 2 MiB each; 2 and 3 at `+0x60_0000` and `+0x70_0000`, 1 MiB each. Device(n) bit 12 chooses memory or I/O, bits 11:0 are the base in 1 MiB units. I/O BARs are reachable only here | software expectation |
| Memory aliases | `0x4000_0000` (32-bit space) and `0x8000_0000` (64-bit space) on head 0, `0xc000_0000` and `0x1_0000_0000` on head 1, each up to 1 GiB; no I/O alias. The IP35 kernel reaches one through a **big window**: a node window is one of six translation entries of the I/O block, each covering a 512 MiB slice of the widget's address space. The entry for window *n* sits at `0x9200_0000_01c0_0000 + (nasid << 33) + 0x160 + 8n` and takes `(widget & 0xf) << 8 \| ((address >> 29) & 0x1f)`, read back at once; the processor then reaches the slice at `0x9200_0000_2000_0000 + (nasid << 33) + (n << 29)` plus the low 29 bits. The 5-bit slice field reaches 16 GiB of widget address space, and at most five windows can be held fixed (shareable), so one stays free. For widget 15, head 0 memory at PCI `0x10_0000` is entry value `0xf02`, and head 1 at PCI `0x20_0000` is `0xf06`. A request that ends above 16 MiB of the widget takes this path; a smaller one gets the widget's permanent small window | established (kernel binary and the public source agree); defined by SGI's header, unused by the PROM |
| Direct DMA | PCI `0x8000_0000` to `0xffff_ffff` maps node memory from the direct-map register (`+0x80`: widget in bits 23:20, offset in 16:0); absent in PCI-X mode | software expectation (SGI's Linux, OpenBSD) |
| Interrupts | eight input pins; INTA of device *d* reaches pin *d* - 1, INTB and INTD reach `(d - 1)` xor 4, INTC reaches pin *d* - 1 | established as IRIX and PROM behaviour; the board wiring of INTB to INTD is **unknown** |

The XBridge window allocator carries over with four windows a head instead of eight. Option cards whose BARs do not fit a
window need an alias, so the first option cards are ones with 1 MiB or smaller BARs.

Four windows is tight. The CD's `vga.sys` takes two (the legacy ports, an I/O window at megabyte 0, and the aperture at `0xa0000`,
a memory window at megabyte 0), the IOC4 takes one for its memory BAR and the stock `Serial` driver one more, in I/O space, for the
UART node. With the disk and the ethernet each in a megabyte of its own the installed system's last boot found no window left for
the aperture: `HalTranslateBusAddress` returned no address for `0xa0000` (read from the HAL's trace output on the Origin 350's Setup
disk) and Windows NT stopped with `c0000143` for `DISPLAY_DRIVER.DLL`; the BCM5701 could not be mapped either. The stage now puts
the disk and the ethernet in megabyte 0 below the aperture, which `vga.sys` already has a window for. Observed: with a window free
the same disk boots past the display.

That sharing needs a display card on head 0, whose aperture window the disk and the ethernet join. On the Onyx 350 and the
two-PIC Tezro the display is on head 1, and head 0 ran out of windows anyway (HAL trace of `tezro-two-pic-desktop`): the
disk's BAR moved from megabyte 0 to `0x0c000000` because the head's window table starts empty, so the stage's placement did
not look served; `vga.sys` probed the ports `0x3b0` to `0x3df` on bus 0, where no card decodes them, and took a window; and
with the IOC4's memory window and the `Serial` driver's I/O window none was left for the BCM5701 at `0x20000`, so `bcm570x.sys`
logged "cannot map the BCM5701". The HAL now keeps a BAR the stage placed and refuses the legacy VGA probe on a PIC head with no
VGA card, as the ip27 and ip30 HALs do. Head 0 then holds the IOC4's memory window, the `Serial` driver's I/O window and one
shared megabyte-0 window, which is three; a Tezro's DM8 ports at `0x0a002000` or an Onyx 350's USB card make four. A host test
walks that sequence for both boards. No guest has booted it yet, and which drivers an audio disk loads on head 0 is not
confirmed by a trace.

**What sits in the slots.** "pci id" is the configuration device number the PROM prints; OpenBSD's logical device is one lower.

| Machine | Head | Device | Part | Basis |
|---|---|---|---|---|
| Origin 350, Onyx 350, Tezro | 0 | 1 | IOC4 `10a9:100a`, revision `0x53` (`0x4f` in one Tezro capture), pin 0 | **established**: every captured IP53 inventory |
| Origin 350, Onyx 350 | 0 | 2 | nothing listed in seven captures; an option card in two further Origin 350 PROM captures (a two-function USB OHCI card, a second SCSI controller) | established for the captures. That device 2 is the second connector of the IO9's bus (bus 1 slot 2, conventional PCI at 66 MHz or slower because it shares the IO9's bus) is **inferred**: it is the only select line the IO9 leaves unused |
| Tezro | 0 | 2 | a TI PCI-to-PCI bridge `104c:ac28`, on all five published Tezro listings and no Origin 350 | presence **established**; the audio chip behind it at secondary device 2 is **inferred** (IRIX's bridge driver and the tower's `1412:1724` chip). The stage numbers the bus (16), opens the bridge and reads secondary devices 0 to 15, and the HAL calls that bus the first NT bus after the heads (bus 2 on one PIC, 4 on two); the prefetchable window is off |
| all | 0 | 3 | ISP12160 `1077:1216`, revision 6, pin 2 | **established** |
| all | 0 | 4 | BCM5701 `14e4:1645`, PCI revision `0x15` (chip id `0x0105`), pin 3 | **established** for the Origin 350 and Tezro captures; the model reports `0x00` |
| Origin 350, Onyx 350 | 1 | 1 and 2 (PCI-X, up to 100 MHz) | the guide's bus 2 slots 1 and 2. Device 2 is a card slot: a published two-module inventory lists an added gigabit card as "PCI bus 2 slot 2" on a slot number that is the device number there. The other connector is device 1 by the same slot-equals-device rule | **inferred**; the guides give no wiring |
| Tezro tower, one processor | 1 | 1 to 3 | head 1 of widget 15, with three slots (device 4 unused): captures show cards at `pci-x/1/2` and at head 1 ids 1 and 3 | inferred |
| Tezro tower, two or four processors | widget 11 | 1 and 2 on each head | buses 3 and 4 are widget 11's two heads, two slots each; which bus is head 0 is **unknown** | inferred (one capture lists adapters at ids 1 and 2 without the head) |
| Tezro rackmount | 0 and 1 | as the Origin 350 | the same riser layout; the optional audio card sits in bus 2 slot 1 | inferred |

The Origin 350 guide gives four slots on two buses, two each, with the IO9 in bus 1 slot 1 (007-4566-001, printed pages 70 and 110); the Tezro
tower has four on one processor and eight, in four buses, on two or four (007-4564-001 p. 38 to 39). A guide "bus" is a PIC head and a guide
"slot" is the configuration device number, both established for bus 1 and inferred for the rest. The IO9 is one full-length card in bus 1 slot 1 whose three
chips answer as devices 1, 3 and 4, so one connector drives three device-select lines; device 2 of that bus is the second connector on the Origin
350 and rackmount Tezro (**inferred**). The Onyx 350 is taken as the same compute module (inferred; the Onyx 350 guide's USB card and PS/2 daughtercard are in [ip35-family section 4.4](ip35-family.md#4-4-the-onyx-350-beyond-the-origin-350-2026-11-29)).

**Behind the TI bridge.** The stock PROM never configures or scans behind it, and its listing of a Tezro shows nothing there
whatever is fitted. IRIX's PCI-to-PCI bridge driver does (secondary bus numbers from 16 up, hardware-graph names `ppb_16`) and
refuses unless the host bus is multi-master, which for a PIC means PCI-X. The HAL reports the bridge as a PCI-to-PCI bridge,
programs nothing behind it and gives NT no secondary bus. So the Tezro tower's onboard audio is out of reach, which is out of
scope already.

**PCI or PCI-X.** A head's mode is read from widget status (`+0x08`) bit 33, 1 meaning PCI-X; IRIX's attach and the SN2 PROM both read it, and
SGI's Linux for the SN2 takes it from the firmware's bus description instead. The speed is Control (`+0x20`) bits 5:4 in both modes (**established**). The
mode follows what is on the bus: a PCI card and a PCI-X card on one bus both run PCI, and a bus holding only PCI-X cards runs PCI-X at 66, 100 or 133 MHz.
In PCI-X mode IRIX gives every DMA request the 64-bit-address flag and returns no 32-bit direct window, and SGI's Linux agrees (`pcibr_dmatrans_direct32`
returns 0). The one capture that prints a mode per bus is an Origin 350 pair on PROM 6.211: the IO9's bus is PCI at 66 MHz (also the guide's statement,
007-4566-001 p. 110), and the second bus, with a dual-U320 SCSI card and a gigabit card, is PCI-X at 100 MHz (**observed**, one capture each). So an IO9 bus
is conventional PCI and has the 32-bit direct window; an option bus fitted only with PCI-X cards does not. The Tezro and Onyx 350 heads are **inferred** the
same for the IO9's head and **unknown** for the others. The model's buses are conventional PCI and model no PCI-X mode, so it cannot show the difference
(P10). The ISP12160's data sheet (a 66 MHz, 64-bit PCI 2.1 part) agrees with the IO9 bus being conventional.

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
8 MiB with the same window scheme (observed, IP35 spike), and its second head sits `0x800000` above the first. A BAR larger than a
device window is reached through a Bedrock big window and the PIC's memory alias (section 3.3, where the entry arithmetic is); the first option
cards still have BARs of 1 MiB or less, and the HAL gains the big-window route when a larger card is wanted.

A miniport written for the ISA bus (the CD's `cirrus.sys` and `vga.sys`) asks `HalTranslateBusAddress` for the legacy VGA ports (`0x3b0` to `0x3df`, `0x1ce`) and
memory (`0xa0000` to `0xbffff`) with the ISA interface type. The board has no ISA bus, so the HAL answers those, and only those, as PCI addresses on the first bus that holds a
VGA-class controller; any other ISA address is refused (unknown: whether the bridge or the IOC3 decodes other legacy ranges). On a Tezro the bus behind the PCI2050 has its own
memory window, sized by the stage from the memory BARs of the cards behind it, in whole megabytes up to the 2 MiB one head window serves (64-bit BARs and BARs above 2 MiB are not placed), and the HAL reads that window back from the bridge.

On a PCI bus the CD's `cirrus.sys` does not use those ISA ports when the card reports a second range: it moves its VGA port ranges to that range's start plus `0x3b0` and `0x3c0` (observed in the MIPS miniport's PCI branch, which checks the chip with a write and read of the graphics index at BAR1 plus `0x3ce`). The CL-GD5446 data sheet (Technical Reference Manual, November 1996, 9.2.1.3 and Table 9-3) puts its VGA registers in the first 32 bytes of BAR1 at the port minus `0x3c0`, and QEMU's `cirrus-vga` matches that, so the miniport's check reads a BitBLT register and the PCI branch fails. The HAL therefore does not assign that BAR (vendor `1013`, device `00b8`, BAR1); the miniport then keeps its legacy ports, which the card decodes as PCI I/O cycles through an XBridge device window in I/O mode. Which of the miniport and the data sheet describes the shipped silicon is unknown.

With the legacy ports reached, the CD's `cirrus.sys` (Build 1381) still fails, and the failure is in its mode table, not in the bus. It reads CR27 (`0xb8` on the data sheet and on QEMU, so chip type 46, the 5446), passes its SR6 and chip checks, and runs its mode loop; each of the 88 table entries is kept only when the entry's chip mask holds the chip's bit and the entry has a register table for that chip. Read from the loaded image after a failed boot (the table in guest memory, entry flag byte at +60), no entry was kept. The table's 8-bit and 16-bit entries carry a mask of zero or of the older chips (bits `0x3c`), and its planar and 1152 x 864 entries have no register table for chip type 46. By the code, `HwFindAdapter` then returns 87 (`ERROR_INVALID_PARAMETER`; the return value itself was not captured), which would leave no `\Device\Video0` for text-mode Setup to open, and `STATUS_OBJECT_NAME_NOT_FOUND` (`0xc0000034`) is the "(0, 0xc0000034)" of the error screen (inferred). The Origin 350 shows the same screen. This is neither our HAL nor QEMU: the data sheet agrees with QEMU's chip ID, and the driver has nothing to offer for that chip (observed in the image and one guest run; not tried on a real card, and not tried with a later service pack's `cirrus.sys`). With the same card named `S3` in the stage's tree (stock `vga.sys`), `origin300-setup` runs text mode, GUI mode and two restarts to System Properties at 640 x 480 (one run, crops not recorded). The owner's choice of the CD's own `cirrus.sys` for the headless console therefore cannot be met by the stock file. The stage names every PCI display `S3` (`stage_nodes::DISPLAY_NAME`), so the card stays the Cirrus CL-GD5446 and the CD's `vga.sys` drives it; a service pack's driver, if one supports the 5446, or an OEM miniport would replace that.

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
"Interrupt send"). On the PIC the per-pin destination (`+0x130 + 8n`) holds the **vector, the Bedrock level, in bits 55:48 and the
address in bits 47:0** (RE-11, established as what IRIX writes; **established** that SGI's Linux 5.3 retargets only bits 47:0 and its 2.4 writes the
whole word with 63:56 zero, and only IRIX leaves 63:56 alone). The address is `(nasid << 39) + 0x0000_8000_0180_0000 + 0x90` for a processor on
the node's first interrupt-pending interface and `+ 0x20_0090` for the second (**established** arithmetic; the reading of the nasid and interface fields
is inferred), which for node 0 is `0x8000_0180_0090`; the PIC sends a set packet to it when a pin goes active, and the data word is **inferred** to be `0x100` or-ed with the vector.
The model's reading of the pin word as the level in bits 63:48 is wrong for every writer (P11). The per-head widget destination is **not settled**:
IRIX 6.5.30 writes `+0x38` as one 64-bit register with the target widget in bits 51:48 (the Bedrock's own widget, 0xa on a Tezro and 0xb on an Onyx 350), and the PROM's
self-test and SGI's Linux 2.4 write a Bridge-style `+0x30` and `+0x34` pair, so which the PIC implements is **unknown**; the HAL follows IRIX. The PROM's `+0x3c` store is
always `0x0180_0090`; `0x01a0_0090` is the node register its self-test polls. There is no arithmetic from pin to level: IRIX's allocator takes one free level per
pin from the target processor, avoiding the hardwired levels 0 to 9, 103 to 106 and 121 to 127, and every device on a pin shares it. The HAL
keeps OrigiNT's rule (level = 16 + pin on the first head, + 8 per further head, so 16 to 31 for one PIC and up to 47 for two; bus level = pin + 1 for
miniports), which clears the reserved ranges, and checks the chosen levels against those the stock PROM uses before trusting them.

The Bedrock's entry widget differs by machine: `0xa` on the Origin 300 and Fuel models (approximation for the Origin
300, observed for the Fuel), `0xb` in the one published PROM trace of a four-processor IP53 module that reads as an Onyx 350
(observed; the product is inferred, and why `0xb` is unknown), and unknown on a real Origin 350 or Tezro. The stage no longer assumes `0xa`
(`7ae13ab8`): it reads bits 3:0 of the Bedrock's widget control register (chips `devices/bedrock_ii`, `widget_control`, II + 0x20)
through the hub window before it touches a head, and its console line says so (software expectation: reading a Bedrock register back
is not a reset value). An earlier plan read bits 23:20 of head 0's direct-map register, which the stock PROM wrote; read before the
stage's own bring-up it gave `0` on the model, so it was dropped. The stage carries the widget in the platform block and the HAL reads
the same register again, so the direct-map word (`0x00b0_0000` on an Onyx 350, section 4.6) and each pin's destination widget follow
it. A value below 8, or a bridge's own widget, stops the stage with a message and gives the HAL a bug check;
neither falls back to `0xa`. The Origin 300 and Fuel stage (`devarc/src/ip35.rs`) reads the same register.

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
`0x8000_0000 + P` with the direct-map register as the firmware left it. The PIC's direct-32 swap control had the opposite sense to the XBridge's in the model (an approximation on its manual page); QEMU `44c1ecee00d` later reversed it, so that clear exchanges each word, the Bridge's sense with control bit 9 set (notebook, 2026-11-30). Under rule R (section 2.3) a little-endian host wants clear to leave bytes alone, so the PIC DMA path takes its own test (section 4.9). The PIC has no direct window in PCI-X mode, and the mode is readable (widget status bit 33, section 3.3), so the HAL reads it per head and
refuses DMA it cannot place. For node 0 the direct-map register is `0x00a0_0000` on a Tezro and `0x00b0_0000` on an Onyx 350 (the Bedrock's widget in bits 23:20,
offset 0, bit 17 clear): the IP35 PROM writes it (head init, as a four-byte store to `+0x84`) and IRIX writes the same value by a 64-bit read-modify-write
(**established**), so a model needs the widget field and nothing more. The window serves PCI `0x8000_0000` to `0xffff_ffff` as the first 2 GiB of the node's memory.
IRIX's own ISP12160 and BCM5701 drivers do not use this window but the 64-bit direct form: bits 63:60 the target widget, 59 prefetch, 58 precise, 57 the
second virtual channel, 56 barrier, 55 swap and 47:0 the physical address (**established** as what software sets; the meanings of precise and the channel bit
are **inferred** from the XBridge's Table 88 and the byte positions under swap are unknown). Our drivers use the 32-bit window on a conventional-PCI head, as the IOC4's
IDE driver does in IRIX. The one little-endian DMA run on the PIC model, 2026-11-30, saw the stage's ISP12160 rings arrive with their 32-bit words exchanged on QEMU `811656ae350`, because the stage keeps Device bit 19 clear under rule R; rule R's DMA half is unsettled.

**Memory beyond the direct window.** A run whose pages the 2 GiB direct window does not reach is mapped through the translated window
(PCI `0x4000_0000` upward, 4 KiB pages) with one entry per page, in every head's table because the HAL does not know which head a device is behind. An
entry is valid (bit 0), coherent (bit 1), carries the target widget in bits 11:8 (the Bedrock's, taken from the direct-map register; the field width is
**inferred**) and the page address in bits 47:12; the PIC's table is 1024 entries at `+0x10000` of each head (**established**, the IRIX attach clears
them), and bit 29 of a translated address selects swap, which the HAL leaves clear. The XBridge's real table size is **unknown**, so its boards are
held to the 512 entries the QEMU model has, and the byte order of its table keeps the existing `set_ate` approximation. The 64-bit direct form
is not used: the IOC3, OHCI, ICE1724 and ISP12160 are 32-bit masters. `IoMapTransfer` maps as far as the free entries go and the driver maps the rest;
`IoFlushAdapterBuffers` (once for a whole scattered transfer, so it frees every run) and `HalFreeCommonBuffer` give the entries back, and a transfer that finds none free stops the machine with HAL code 9.
In a crash dump the flush names no address (`diskdump.sys` passes 0 for 0 bytes), so it frees every entry mapped since the dump began.

### 4.7 Restart, RTC, environment and console

| Item | Design |
|---|---|
| Restart, halt, power-off | IRIX's paths (established, chips `platforms/ip35/restart-halt-and-power-off.md`): store the restart word (`0x0ead0040` restart, `0x0ead0030` halt, `0x100` ORed in) to local-block `+0x8010`, wait 1 s, store 1 to `NI_RESET_ENABLE` and 6 to `NI_PORT_RESET`. The return-to-IRIX path still resets with 4. Power-off sends the L1 text command `* pwr d` (string and call established, the L1's reading inferred); request `0x2005` is not used, its meaning is unknown. Which stage of the PROM stops at its menu after a halt is unknown. [Item 15](../status/firmware-divergences.md#15-hal-restart-halt-and-power-off-now-irixs-paths-with-what-stays-unknown) has the rest |
| Calendar clock | Origin 300 and Fuel: a 32 KiB M48T35-compatible part on the IOC3 byte bus at `+0x80000`, clock in the top eight bytes, the same code as OrigiNT (an approximation in the model; the real Origin 300 part is unknown and the Fuel board carries a DS1742W). IP53: a clock and NVRAM part on the IOC4's byte bus at BAR0 `+0x80000` (the same part holds both), 32 KiB or more as the PROM uses it, clock in the top eight bytes (an M48T35 or DS1744 map; the part itself is **unknown**, and the DS1744 is a fit, not a fact), reached with byte accesses at offset xor 3 (approximation in the model). One routine with a base address. The model starts a blank clock at a 1968 year base (OpenBSD's IP35 rule); NT's two-digit year pivot is OrigiNT's open item |
| Boot variables | the stock PROM's command monitor keeps its variables in the Timekeeper NVRAM, in the same table as the IP27's (layout revision 4); the flash records at `0x9e0100` are the CPU PROM's own log (**observed** on the Origin 300 model, [os-type section 11](os-type.md#11-corrections-found-by-the-ip35-nvram-check); QEMU's `ip35.rst` says boot flash, a correction to send upstream). The port keeps every NT variable in a small file on the system partition, as OrigiNT does for the variables the IP27 NVRAM lacks |
| Console | Origin 300 and Fuel: IOC3 UART A, OrigiNT's code. IP53: IOC4 UART 0, a 16550-compatible byte window (section 4.9 has the lanes and bring-up; the spike's print from a little-endian stub came from a model with no little-endian PIC mode and is not evidence for hardware). Never the L1 UART: it carries a framed protocol, raw stores print nothing, and only 64-bit accesses work (observed, IP35 spike) |

### 4.8 SMP (stage 5)

**Done on the Origin 300**: NT's multiprocessor kernel runs on two processors to the desktop (`origin300-prom-desktop`). The model fits them diagonally, interface 0 slot A and interface 1 slot A (CPU number
registers 0 and 2), not as slots A and B of one interface. A processor learns its position from its own CPU number register; the local register window reaches
the reader's own interface, so IPIs and interrupt masks go through the node-named window (`0x0180_0000 + 0x200000 * interface`). FrameMask is per
processor and is written on each. Device interrupts are enabled for the first processor only.

**Done on the Origin 350** (QEMU, not hardware): four processors under NT 4.0 Server (`origin350-mp-prom-desktop-server`) and two under Workstation, its licence limit
([Origin 350 status](../status/ip35-origin-350.md)). Device interrupts are spread over the two processors of the first interface: the disk's and the Ethernet's
stay on processor 0 and the IOC4's goes to processor 1 (`origin350-profile`). The Onyx 350's four-processor check has not been run.

OrigiNT's design, with the Bedrock's four CPU slots per node. The `origin300` machine needs at least two CPUs and
`origin350` four (observed, IP35 spike), so every stage parks the others from the start: devarc reads the Bedrock CPU
number and parks every CPU but slice 0 on a restart block. A restart through Q1 restarts every CPU, so the park must
also be the restart entry's first test. IPIs use bank 1 levels unmasked only on the target CPU.

### 4.9 Deltas for the PIC machines

Sections 4.1 to 4.8 hold for the Origin 350, Onyx 350 and Tezro except as below. One HAL serves both families, as it does the
Origin 300 and Fuel: the platform block's board kind selects the bridge accessor, and the HAL is named like the PROM, `hal-ip35`, with
a model id per board (decision 8). The PIC's registers go in the crate `pic` (named by the owner in [D-0028](../decisions/D-0028-port-and-driver-names.md); built 2026-11-27 with host tests for the head bring-up, configuration cycles, the four device windows, interrupt routing and the direct window; the HAL uses it for the head checks, pin routing, configuration, windows and slot assignment, the stage not at all. The IOC4's UART and byte lane are in the crate `ioc4`, also host-tested only).

| Area | Delta | Rating |
|---|---|---|
| Register access | `ld` and `sd` only, at the register's own offset: no 32-bit word view, so X6 does not arise. The identity read masks the doubleword's low 32 bits; QEMU's model answers with the register in the high word today (P2). The IP35 PROM does make four-byte accesses to the PIC window (Control's low word at `+0x24`, the direct map's at `+0x84`), so a four-byte access is not refused by the chip, only unsupported as a half-store of a 64-bit register (SGI's erratum) | software expectation (SGI's erratum; SN2 PROM reads at `+0`); established as PROM code for the four-byte stores |
| Platform block | version 5, board kind 6 for the IP53 family, written by the stage and decoded by the HAL through one shared encoder (`pic::block`): version, kind, the PIC's widget, the Bedrock's widget, nasid, CPU slice count, the IOC4's pin and device, then the occupied-device masks of head 0 and head 1 (10 words). **Version 6** adds a second PIC (a Tezro's two- and four-processor board): the same 10 words, then the second PIC's widget (0 for none) and the masks of its two heads (13 words); the HAL's three words (environment page, its size, the way back to IRIX) follow either. The stage writes version 6 only when widget 11 answered as a PIC, so every other board's block is byte-for-byte version 5, and a version 5 block decodes as one PIC. The HAL never probes | design (version 5 observed on the model; version 6 host-tested only) |
| Bring-up of a head, in order | read the identity and refuse any part but `0xd102` or `0xd112` at revisions 1 to 3; read widget status `+0x08` bit 33 and record the head's mode (decision 6); Control: widget number in 3:0, the head's bus number in 55:48, bits 62:61 and 47:40 clear, 31:30 set, 29 set unless revision 1, 21 clear (4 KiB pages, as the PROM leaves them), then **bit 9 clear last**, then read Control back; `+0x108` 0, `+0x110` all ones, `+0x128` 0; direct map `+0x80` offset 0 and the widget field (23:20) set to the Bedrock's widget; response buffers `+0x280` and `+0x288`; on revision 1 only, request timeout `+0x28` = `0x750`; every swap bit clear (Control 22, Device 13 and 19); Device(n) from the window allocator. Every write is 64-bit. The sequence is the union of IRIX's attach and the SN2 PROM's set-up, both written out on the `chips` PIC page; the stock IP35 PROM writes no Device word | software expectation for each write; the order, and bit 9, are ours |
| Interrupts | OrigiNT's rule, one level per pin: 16 + pin on the first head, + 8 per later head, the Tezro's second PIC after the first. Per-pin destination `+0x130 + 8n`: the level in bits 55:48 and the Bedrock's interrupt-pending-modify address in 47:0, written by read-modify-write so 63:56 stay as they were; widget `+0x38` bits 51:48 point at the Bedrock (the IRIX layout, section 4.4); the enable is `+0x108` bit *n*. The IOC4's one pin fans out through a second demultiplexer on its two status words (section 4.4) | pin to level is a choice; the destination word established as IRIX's writes; the widget register layout unknown |
| **End-of-dispatch force** | a PIC sends one packet when a pin goes active, not while it stays active, and does not resend. After a level's handlers return, the HAL reads status (`+0x100`) and, if the pin is still active, writes force-with-pin (`+0x1c0 + 8n`). IRIX and SGI's SN2 Linux both do this. QEMU's model keeps a held input as a level source, so a test that skips the force would pass on it and could hang on silicon | **established** as both consumers' behaviour; the chip's behaviour inferred |
| DMA | direct 32-bit window, PCI address `0x8000_0000 + P`, for every page NT can see (RAM at 0 and bank 1 at 1 GiB sit inside the window's 2 GiB), swappers off under rule R, so the XBridge's DMA path carries over with the PIC's registers. Unavailable if a head runs PCI-X, which the HAL reads from widget status bit 33 and refuses DMA it cannot place. Drivers see a plain little-endian bus | rule R inferred; window software expectation; the mode register established |
| Byte lanes for devices | ordinary functions at natural addresses and values (rule R). The IOC4 numbers its bytes big-endian across the lanes, so its byte-wide registers sit at `offset xor 3` for a little-endian CPU, as the IOC3's do behind the Bridge (observed) and as SGI's Linux on an Itanium lays the IOC4's UART registers out mirrored against IRIX's (**established**, register by register: IRIX's register *r* of a UART is at `+r`, Linux's at `+(r xor 3)`). The xor applies to the **UART blocks** (`0x380` to `0x39f`) **and the byte-bus window** (`0x80000` up) **only**. The ATA task file is a different case, not an xor 3: each register is the low byte of a 32-bit slot, reached by a byte access at the slot base on a little-endian host (no driver here). Everything else, including the keyboard and mouse registers, the serial ring and the interrupt words, is a 32-bit access at its plain offset with its value kept. One constant, `Ioc4ByteLane`, holds the xor | the xor **inferred** (layouts established, the rule that fixes the lane inferred). The spike's plain-offset UART print came from a model with no little-endian PIC mode, so it is not evidence either way (P3) |
| Console | IOC4 UART 0 at BAR0 + `0x380`. With no PROM the HAL gives the IOC4 its BAR in a device window, sets the command register (memory and master; IRIX also sets parity and SERR, `0x146`), then writes the PROM's sequence: `+0x20` 0 then `0xf`, `+0x38` 0, `+0x30` `0x1000f0`, then, as IRIX and SGI's Linux do, serial-mode pin 4 to 0 (RS-232), and programs the divisor. **The UART's input clock comes from the PIC**: the HAL reads Control bits 5:4 of the PIC the IOC4 sits behind and takes 33,333,333 Hz for 0 and 66,666,667 Hz for any other value, falling back to 66,666,667 Hz if it cannot read it; it does not read the IOC4's `+0x24`, which only OpenBSD reads for this. The divisor is the clock plus eight times the baud rate, divided by sixteen times the baud rate and cut to 16 bits, as IRIX and the PROM compute it, refused if the rate it gives is more than 1 percent, **of that resulting rate**, from the request (9600 baud is 434 at 66.67 MHz and 217 at 33.33; 115200 is 36 and 18). The IO9's bus speed field is unknown, but every nonzero code gives 66.67 MHz, which is the **inferred** clock on all three machines. The PROM's early UART set-up is a fixed divisor of 429, 9615 baud from a nominal 66 MHz, and reads `+5`, `+0`, `+5` and `+6` at its end, after writing `+6`, `+7` and FIFO control and the first PROM banner on a real IO9 implies a 66 MHz clock (**inferred**). Ring DMA stays off | PROM and IRIX sequence and the clock source: established as code (the PIC field's meaning inferred) |
| Calendar clock | the IOC4 byte bus's device 0 at BAR0 + `0x80000`, clock in the top eight bytes (`+0x87ff8`: control `+0x7ff8`, then BCD seconds, minutes, hours, weekday, date, month and year), reached through `Ioc4ByteLane`. **Layout 1, with no probe**: IRIX takes it for an IOC4 without probing, and the PROM's monitor probe lands on it for any M48T35-family part, so the HAL does not run the probe (which writes bytes `0xb` and 6). Read: write `0x40` to the control byte, read the six BCD fields, write 0; write: `0x80`, the fields, 0 to the weekday, 0. **Year base 1968**: IRIX's kernel, OpenBSD and the 2015 Linux IP35 port use it, and the PROM's monitor 1970, so a clock IRIX set reads two years late in the PROM; the HAL takes 1968, which agrees with the model | layout and base: established as code; the part on a real IO9 is **unknown** (answered RE-9: no source names it) |
| Wired entries | one pair covers both PIC widgets (section 3.3) | inferred |
| Behind the TI bridge | not scanned; the bridge is reported and left alone | design |
| CPUs | `origin350` needs four; the stage parks three, and the four-processor check does not pass (notebook, 2026-11-30) | observed (spike) |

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

**Stages 2 to 4: a new ISP12160 miniport**, `ql12160.sys` (beside `ql10wnt.sys`; the owner named it), on
`scsiport` with two buses, polled at first and then interrupt-driven on pin 2 of its head (section 3.3). Its sources, in the owner's order:

1. `chips` `devices/isp12160` (reviewed, `5577ffe4`): the host register unit RE-7 asked for. The default register bank, the three banked windows,
   the HCCR commands, the mailbox protocol and the mailbox command list in the order the sources send them, 64-byte request and response entries
   with the 64-bit-address types, and the NVRAM layout, graded against IRIX's header and the shipped object, OpenBSD's `qlw(4)`, NetBSD's `isp(4)`
   and Linux's `qla1280`. No QLogic programming manual is held, and no source states a register's reset value. The parallel SCSI chips have **no init-control block**
   in host memory (the Fibre Channel parts do): initialisation is the mailbox commands plus the two queue-init commands. Three IRIX
   facts the page corrected: the shipped 6.5.30 object **never sends the HCCR BIOS command `0x9000`** (the 6.5.7 source and both BSDs do, and Linux ORs it into one write), and the
   miniport may follow either since all work on this chip family; burst mode is set only in the registers at `0x80` and `0xc0`, not `0xa0`; and a command that does not use mailbox 4 or 5 must not load them,
   because they double as the queue pointers, which IRIX's routine honours by skipping mailbox 4 for `0x53`, `0x32` and `0x38` and mailbox 5 for `0x09` and `0x38`
   (the skip is read from the code; that it protects the pointers is inferred).
2. OpenBSD's `qlw(4)` and NetBSD's `isp(4)`, both of which list the 12160 and are BSD-licensed: the driver is adapted from
   them with attribution.
3. Linux's `qla1280` for facts only, the ISP12160A data sheet and the QLA12160 guide (Library).
4. What IRIX's shipped controller object and PROM diagnostic do, read through the `chips` pages and never copied.

QEMU's `qlogic-isp` model is a test bench: it executes no RISC microcode and accepts a download, so the miniport runs on the
model without firmware, which a real part cannot do. Where `qlw` and the model disagree the model is checked against `qlw`.
On hardware the chip needs its microcode loaded by the host. **Owner decision (settled): the miniport ships QLogic's public firmware, not IRIX's.** IRIX's controller object carries a
27,706-byte image (banner "ISP1216 Firmware Version 10.04"), SGI's copy, which is not redistributable. The public image is firmware 10.04.42 (18 April 2003) in Linux's
`linux-firmware` as `qlogic/12160.bin` (14,025 words, length word `0x36c9`; 14,022 of its words equal the BSDs' 10.04.41 image), listed as redistributable under the
three-clause BSD licence with QLogic's copyright, which permits redistribution in binary form if the notice and disclaimer are reproduced in the documentation (QLogic's own original publication is not established beyond a 2015 commit message in that repository, and Linux's earlier file list called the image "allegedly GPLv2+, but no source visible"). So the driver
package carries the image and the licence text, and the load address is `0x1000` as for IRIX's. That the public build runs on an IO9's chip is expected (Linux and the BSDs run it on this
chip family), not observed. The chip crate `qlogic-isp` (built 2026-11-26 for the Fuel: reset, microcode load, both buses, rings, completions) is shared by the stage's Fuel build and the miniport, as `wd33c93` is shared on the Indy; the stage's ISP1040 initiator (`devarc/src/isp.rs`) stays its own code. `ql12160.sys` runs on QEMU's `fuel` from head F (bus 1) with the HAL routing that head's pins ([ip35-family section 10](ip35-family.md#10-what-ran-on-2026-11-26)); it runs on QEMU's `origin350` from head 0 (bus 0) on the PIC's pin *d* - 1, to the logon screen ([ip35-family section 13](ip35-family.md#13-nt-on-the-origin-350s-pic-to-the-logon-screen-2026-11-27)); the Tezro desktop check boots from it too. Both channels are probed, targets 0 to 15; which channel serves the internal disks and which the external
connector is **unknown**. Rejected: patching `ql10wnt.sys`'s identifier to `1216`. It would load against the model and fail on any
real ISP12160, whose firmware and channel registers differ (inferred), and it edits a Microsoft binary.

### 5.2 Keyboard and mouse

**The Origin 300's IO-8 has no PS/2 ports** (**observed**: an OpenBSD boot of an Origin 300, via QEMU's IOC3 page), so OrigiNT's IOC3 port driver has
nothing to talk to there: on the model, mapped through PCI bus 1, its reset replies are all zero. The board's keyboard and mouse are USB, on the Lucent OHCI
(`11c1:5802`, two ports) at head F device 5, function 0: PCI revision `0x10` (revision C in the USS-312 data sheet), OHCI 1.0 with the legacy-support bit set, as two
OpenBSD boots of an Origin 300 print (**established**). Its interrupt is XBridge input 5 (INTA of device 5): a **software expectation**, the number OpenBSD and IRIX derive from the pin
and the device number and OpenBSD prints on all three captures, with delivery shown only on a Fuel carrying the OPTi part. The Onyx 300 guide's example hardware paths put **a hub on
root-hub port 1, with the keyboard on its port 1 and the mouse on its port 2** (printed as `usb/1/1/keyboard` and `usb/1/2/mouse`); the Origin 300 uses the same I/O board (**inferred**),
so the driver must enumerate through a hub and cannot assume a device on a root port. NT 4.0 has no USB stack, so the Origin 300's input needs a polled OHCI driver with a small hub driver (built as `usbohci.sys`), presenting a boot-protocol HID keyboard to the keyboard class driver, shaped like `ioc3kbd` (sources: the OpenHCI 1.0a specification, the Lucent USS-312 data sheet and OpenBSD's `ohci.c` and
`ukbd.c`). What IRIX does to this controller that the specification does not say, from the IP35 kernel's USB objects (**established** as code): reset the controller, wait 10 microseconds, write
`HcControl` 0, wait 10 ms, point the communication area at host memory, write `HcControl` `0x3c`, set the largest data packet and periodic start from the frame interval, go operational, clear every pending
interrupt and enable `0xc000001b`; write root-hub descriptor A `0x900` (per-port power switching and over-current reporting) and descriptor B `0xffff0000`, clear every port's power, then power the ports one at a time
waiting up to a second for each to read back; use 32-bit accesses through base address register 0; and, for a Lucent `5801` or `5802` on a bridge, raise the bridge's PCI retry hold field to 4 (and write a Hub timeout field, `0x4e20`, whose effect is unknown). The stage
sets the XBridge retry hold on head F as IRIX does; why the part needs it is unknown, and the model does not. Milestone 6's keyboard test moves to that driver on the Origin 300; the Fuel's IOC3 does carry PS/2 and keeps the text below. The IOC3 itself is PCI
bus 1 for NT (head F), so the serial and clock drivers reach it; its interrupt is not routed and the drivers poll.

A Cad Duo (an IOC3 card, SGI part 030-1155-, with PS/2 keyboard and mouse and Ethernet) in head E's option slot was the first route and reached a logged-in desktop on the devarc path. The USB driver above replaced it: with the stock PROM the card makes the PROM report `IOC3 ENET failed diag` on `xtalk/14` and skip the SCSI walk, so the stock-PROM checks take USB input (notebook, 2026-11-26). Old text: `git show 9299e33b6458:docs/designs/ip35-nt-platform.md`. The head E riser has two slots, and a bench display goes in device 3, which the real riser does not have.

For the PIC machines, whose IO9 does carry PS/2 (and, with an IOC3 chip backend, the Fuel):

OrigiNT's IOC3 port driver ([OrigiNT 5.2](origint-nt-platform.md#5-2-ioc3-keyboard-and-mouse-new)) with an IOC4 chip
backend in the shared `ps2port` core (`ioc4kbd.sys`). IRIX's driver uses the same structure and constants at
`0x200` to `0x210` as its IOC3 code at `0x9c` to `0xac` (control, keyboard and mouse receive, keyboard and mouse transmit;
**established** as code), and OpenBSD's `iof(4)` attaches a PS/2 controller (`iockbc`, shared with the IOC3, 32-bit accesses only) beneath the IOC4 along with its serial ports and clock,
so the register logic is the IOC3's with a new base (built as `ioc4kbd.sys`; it logs a model desktop on, [ip35-family 14](ip35-family.md#14-the-origin-350s-desktop-on-the-model-2026-11-28)). Two differences: the interrupt is bit 6 of the IOC4's other status word, where the IOC3's is a bit of its parent word
(section 4.4), and the base comes from the ARC node's platform data. The words are 32-bit and keep their values on a
little-endian CPU. Which controller port reaches which connector is **unknown**, so the driver does what the stock PROM
does: it sends read-ID (`0xf2`) to both ports and takes the keyboard (`0xfa`, `0xab`, `0x83`) and the mouse (`0xfa`,
`0x00`) wherever they answer, three rounds with a 300 ms wait, and treats silence as absent (**established** for the PROM). Set 2
to set 1 conversion is the `ps2` crate's. QEMU's IOC4 attaches a PS/2 keyboard and mouse to its controller whatever the board
(an approximation), which is what the milestone 11 test types into.

### 5.3 Serial

The Origin 300's IOC3 ports use `ioc3ser.sys`, since stock `serial.sys` cannot address the IOC byte lanes (inferred); the IOC4
needs the same, as its UARTs sit at `offset xor 3` (section 4.9). A polled driver for the IOC4's ports 1 to 3, proposed
name `ioc4ser.sys`, built as `ioc3ser` is: a 10 ms timer drains the receiver into a ring, and the IOC4's ring DMA is not
used, which also keeps the IOC4's DMA byte order out of the first drivers. The HAL owns port 0 as the console and debug port.
Each port's RS-232 mode is a general-purpose pin (4 to 7 for ports 0 to 3) the driver sets to 0 (**established**, SGI's
Linux and IRIX). The input clock should come from the PIC's Control bits 5:4 (section 4.9; RE-10), not from the IOC4. The replan's acceptance for the serial driver is a 4 KiB
pattern both ways at 9600 and 115200 baud on each port.

Built (2026-11-28): `ioc4ser.sys` takes UART 1 as COM1 on the shared `serialport` core, polled as above. It sets UART 1's transceiver pin to RS-232 and, for now, takes the clock from the IOC4's `+0x24` bit 0 as OpenBSD does, because the HAL does not yet hand the PIC's speed field to drivers. Load-time loopback has run on QEMU's Origin 350 and Tezro. The 4 KiB pattern went both ways on the Origin 350 (`origin350-serial`, QEMU, 2026-12-06); the Tezro has no data run, and ports 2 and 3 are not claimed.

### 5.4 Network

Stage 1: `amdpcn.sys` with QEMU `pcnet`, or `dc21x4.sys` with `tulip`, in head E, as OrigiNT tests them (neither run).
Onboard network is new work in a later stage: an IOC3 Ethernet NDIS miniport (`ioc3net.sys`, built and run on the Origin 200) for
the XBridge family, and for the PIC family a BCM5701 NDIS 3.0 miniport, `bcm570x.sys`, built as `seeq8003` and
`ioc3net` are. The part on the IO9 is `14e4:1645` at PCI revision `0x15` (chip id `0x0105`, config `0x68` bits 31:16), on pin 3, in the captured
Origin 350 and Tezro listings (**established**); the model reports revision `0x00`. Its sources, in the owner's order: `chips`
`devices/bcm5701` (reviewed, `5577ffe4`), which now holds what RE-8 asked for, then OpenBSD's `bge(4)`, BSD-licensed, as the skeleton; Linux's `tg3` for facts, Broadcom's programmer's
reference (57XX-PG105-R, in the Library) for registers, and IRIX's Broadcom driver behaviour through `chips`. Facts the driver needs, from that page:

- **Identity.** Key quirks on the chip id read from config `0x68`, never on the PCI revision byte (PG105 and the capture disagree on the byte for a B5). IRIX refuses a controller without an
  SGI subsystem id (`10a9:8010` to `8012` for this part, which one the IO9 carries is unrecorded), so the NT miniport matches the Broadcom ids and does not require one.
- **Station address and NVRAM.** The chip's boot code fills the MAC address registers at BAR `+0x410` from the board's serial EEPROM after reset, and IRIX reads them back; the BCM5701 has **no NVRAM interface** (PG105 marks the block not applicable
  and IRIX skips its strap register for this device). So the miniport reads the address from the registers and the registry is the fallback, as `ioc3net`'s is. IRIX prints addresses in SGI's `08:00:69` block (**observed**). The PHY is the integrated one at MII address 1.
- **Swaps.** IRIX sets the miscellaneous host control word with its swap bits on (`0xba`) and puts none in the mode word, leaving the byte order to the PIC's DMA flags. `tg3` refuses a 5700-to-5704 part with no PCI-X capability even on a conventional bus, so the model must present one (P8). The chip is internally 64-bit big-endian; under rule R
  the ordinary little-endian-host path of `bge` applies, with the 64-bit-phase question of section 2.3 open.
- **DMA control word** (config `0x6c`): IRIX builds it from `0x76400080` for this device, so it writes **`0x765b0480` on a conventional-PCI bus and `0x764b0080` on PCI-X**, with the memory-read-multiple bit `0x400000` set, as `tg3` does for the 5700 and 5701. It adds assert-all-byte-enables (`0x800000`) only for the 5704 and 5800. The earlier
  readings `0x761b0480` and `0x760b0080` were wrong.
- **Coalescing.** The host coalescing mode register is written `0x402` and then `|= 0x100` (the 32-byte status block size, because the chip id is not in the `0x70xx` or `0x71xx` families), so **`HOSTCC_MODE` ends `0x502`**. At a standard MTU the tick and frame registers take the defaults:
  receive 900 microseconds and 130 frames, send 4500 microseconds and 64 frames; above a 1500-byte MTU, 336, 32, 256 and 32. The adaptive scheme with a 28-microsecond receive tick that was read earlier is dead code in IRIX's object.
- **Rings.** A standard receive ring, the jumbo ring only above a 1500-byte MTU, the mini ring off, one send ring of 512 entries and one receive-return ring of 2048, send descriptors in host memory.
- **B5 quirks.** `tg3` and OpenBSD force 32-bit DMA reads (GRC mode bit 15) and align receive buffers in PCI-X; IRIX applies neither. Whether the IO9 needs them is unknown.

The replan's acceptance for the Ethernet driver is ten of ten ICMP echoes each way
through QEMU's user-mode network backend. QEMU's `bcm570x` model is the test target, a bench and not a specification.

### 5.5 Display

VPro and InfiniteReality are out of reach. The Origin 300 takes QEMU's `VGA` in head E with OrigiNT's `originfb.sys`
(Bochs VBE interface, 800x600 at 16 bits, the two BAR2 writes QEMU wants) unchanged, through the refill extension. The
PIC machines stay headless first (serial console, smoke driver over serial). The model's source and qtests place cards at
devices 1 to 4 of both heads, so a VGA in a head 1 device window should work once the PIC's little-endian mode exists: its
1 MiB framebuffer fits a 1 MiB window and its registers another. That has not been launched (P5).

### 5.6 The driver set for the PIC machines

Names are proposals; naming goes to the owner (decision 2). Each driver's register logic lives in a chip crate tested on the
host against the recording backend, and the driver holds only the NT glue, as in `drivers/README.md`.

| Driver | Drives | NT port | First source after our reverse-engineering repositories | Milestone |
|---|---|---|---|---|
| `ql12160.sys` | ISP12160, both channels | ScsiPort miniport over a `qlogic-isp` chip crate | OpenBSD `qlw(4)`, NetBSD `isp(4)`; QLogic's public firmware | 8, 7 |
| `ioc4kbd.sys` | IOC4 keyboard and mouse | keyboard and mouse port driver on `ps2port` | OpenBSD's `iof(4)` and its `iockbc`; the IOC3 driver | 11 |
| `ioc4ser.sys` | IOC4 UARTs 1 to 3 | serial port driver | the `ioc3ser` driver; OpenBSD's `com_iof`; SGI's Linux for the IOC4's pins | 11 |
| `bcm570x.sys` | BCM5701 | NDIS 3.0 miniport over a `bcm570x` chip crate | OpenBSD `bge(4)`; Broadcom's programmer's reference | 12 |

OpenBSD does drive the IOC4 (`iof(4)`: the four 16550 ports, the PS/2 controller and the clock), and has no driver for its ATA channel, serial ring DMA, GPIO pins or external
interrupt; NetBSD has no IOC4 driver (chips `devices/ioc4/openbsd.md`; the earlier "no OpenBSD driver" statement was half wrong). The IOC4's ATA channel has no driver here: no NT driver exists on the CD (`atapi.sys` is a PC IDE miniport), the model does
not implement ATA, and the ring and descriptor DMA it needs is the part of the IOC4 whose byte order is least understood
(section 2.3). Its task-file lanes differ from the xor-3 rule (section 4.9). Whether it stays out of scope is still open (decision 5).

## 6. Firmware

### 6.1 First: devarc (the proving path)

Superseded. On the Origin 300 the NT ARC stage (`devarc/`, feature `ip35`) did this work, because devarc's RAM disk cannot be loaded when no RAM answers before the memory configuration is written, and `devarc/src/board/ip35.rs` was never written. Section 6.4 describes the stage; the old text is `git show 9299e33b6458:docs/designs/ip35-nt-platform.md`.

### 6.2 The stock PROM and the chain loader

The stock IP35 PROM runs to its menu and boots a big-endian shim from a volume header, as OrigiNT section 6.2 describes. The boot checks run this route on the model. The shim
reflashes a dual-order boot block and our little-endian entry (clearing bit 15 of the mode word at `+0x64`) and cold-resets; the
hardware's replay of the word is inferred, and `setmodebits` is the observed precedent for the write. This keeps the PROM's memory,
bridge and PCI set-up. It needs no emulator property now that QEMU models the replay (commit `9da262fdc5c`, and the model must stop overwriting
bytes `0x60` to `0xaf` (RE-7). The harness restart of the CPUs at a RAM entry (Q1) is the proving path. Design: [chain-load](chain-load.md).

### 6.3 Later: the PROM clone

The rebuilt IP35 PROM of the [PROM pipeline](prom-rust-pipeline.md) (stock PROM 6.210, 1,476,264 bytes) replaces both,
after the O2's. Its little-endian variant does not by itself make real hardware boot NT: the CPU's byte order on IP35
is decided before any PROM code runs ([section 2.1](#2-1-the-cpu)).

### 6.4 The NT ARC stage on the PIC machines

The stage is `devarc/src/ip35.rs`, extended, not a second front-end: the Origin 300's constants (heads E and F, the IOC3, the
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
   (**inferred** from the decode and the Bedrock page's code list). What the PROM itself does is now ordered (RE-13, `69a99653`, PROM 6.210, with 6.211 instruction for
   instruction the same): it **never brings up bank 0 alone**, and no source says which of its steps are required. It enables eight banks
   in a test layout (code 5 each, bits 58:56 set to 7, bit 61), probes the DIMM sockets and sizes each bank with directory-carrier accesses, then writes the final layout, with the data and directory ECC-ignore bits
   set around the first tests. Around the word it first issues the DDR initialisation commands (two batches, 78 microseconds apart, with the refresh interval set between them: 7.81 microseconds, `7810 * clock / 1e9` in clocks with bit 63 enabling it) and
   later relaxes refresh to 15.62 microseconds for smaller DIMMs. A reduction that keeps what is on the access path to bank 0, **inferred and untested**: the two command batches
   with the refresh enable and wait between them, the ECC-ignore bits left set until RAM and directory have been written once, then the final word for bank 0 alone (`0x51` with the high bits as the
   test layout carries them), then the ECC bits cleared. The model needs only the final word. Whether the commands precede or follow it on silicon is unknown. NT is told about bank 0 and, to stay inside KSEG0, no more than
   its first 512 MiB (section 3.1).
3. **Bridge and console.** For each PIC widget the platform block names: identity check, head bring-up in section 4.9's order,
   BARs from the window allocator, the IOC4's bring-up and polled UART 0 as console. The stage maps the widgets with the one even-odd
   pair of section 3.3.
4. **Disks.** Probe head 0's ISP12160 (both channels, targets 0 to 15) and any ISP1040 option card in a head 1 device, with
   the `qlogic-isp` crate; INQUIRY and READ CAPACITY as the Origin 300's stage does. The tree gets one adapter node per channel; whether
   NT's `scsi(n)` numbering wants a node per channel is checked at milestone 7 (**unverified**).
5. **Tree and hand-off.** The ARC system node carries the platform block (next version, section 4.9), the `PCI` bus nodes
   scsiport looks for (one per head, in NT's bus numbering), the IOC4's serial port and the memory descriptors. The ARC
   identifier is the proposed platform name `SGI-IP35` as on the Origin 300 plus a board id for each machine (decision 2). The environment is
   RAM only: the IP35 PROM keeps its own in the Timekeeper NVRAM. `HalReturnToFirmware` resets the node and the harness repeats the start.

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
| Q8 | BCM5701 at PCI revision `0x15`, chip id `0x0105` (config `0x68`), with a PCI-X capability | captured Origin 350 and Tezro listings; `tg3` probe contract | established for the revision; software expectation for the capability |
| Q9 | A TI PCI-to-PCI bridge `104c:ac28` at head 0 device 2 of the Tezro boards, with the audio chip behind it (QEMU's `tezro-ip53` builds both) | five Tezro listings, TI's data manual | established for presence; the class code is inferred from TI's manual |
| Q10 | PCI or PCI-X mode of each PIC head reported in widget status (`+0x08`) bit 33, and no direct 32-bit window in PCI-X mode | IRIX attach and the SN2 PROM read the bit; SGI's Linux for the SN2 PIC | established for where software reads it; software expectation for the window |
| Q11 | The PIC's per-pin interrupt destination read as the vector in bits 55:48 and the address in 47:0, not the level in 63:48 | what IRIX, SGI's Linux 2.4 and 5.3 all write | established as the writers' behaviour; a model bug to fix |

Q1 and Q2 have landed (QEMU `d48d8dabc8b`, commits `af6cbf95158` and `d48d8dabc8b`) and Q4's card placement on the Origin 300 is accepted; its slot
interrupts are commit `2b494d60f2a`. QEMU leads: none of these lands in shoji. The emulator change for the XBridge was the first
dependency of stage 1, as the Bridge change was for OrigiNT; Q5 and Q7 are the first dependencies of stage 3.

### 7.1 What the PIC model must show

Before shoji builds on QEMU's PIC, each of these has a qtest or a launch on the page that carries its rating. They are what
the design needs of the model, not claims about hardware; every one is an **approximation** or **inferred** and is labelled so.
At `ef0dfe233d2` the model stored Control bit 9 and ignored it, applied the big-endian lane rule for processor accesses, answered a 64-bit identity read with the register in the high word, read a pin's destination word as the level in bits 63:48 (wrong for every real writer, P11) and modelled only conventional PCI (QEMU `pic.rst`, **observed**). A little-endian PIC change (`533beeb4c28`) is in QEMU `811656ae350`; which rows it settles has not been re-read here.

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
| P10 | widget status bit 33 reports a head's bus mode and the 32-bit direct window refuses in PCI-X mode | RE-5, Q10 | qtest on the status register and the direct window |
| P11 | a pin's destination word is read as the vector in bits 55:48 and the address in 47:0, with 63:56 untouched; QEMU's PIC reads bits 63:48 as the level, which is a **model bug** for every writer (IRIX, SGI's Linux 2.4 and 5.3) | RE-11, Q11 | qtest writing the IRIX layout and checking the level the Bedrock receives |
| P12 | a configuration-space-only TI PCI-to-PCI bridge `104c:ac28` answers at device 2 of head 0 of widget 15 on the Tezro boards, and the bench display sits elsewhere | the same gap as Q9 and the bridge half of P8, listed here so every PIC gap is in one place. Every published Tezro listing has the bridge (**established**); QEMU's Tezro has none, so the bench display takes that slot (**observed**, from the Tezro checks' own notes) | qtest reading vendor and device at device 2; then the launch of milestone 13, where the stage reports the bridge and the HAL leaves it unscanned (`tezro-two-pic-desktop`, with a marker for the bridge still to be added) |
| P13 | a pin of a head of widget 11 raises the Bedrock level the HAL expects (32 + pin on head 2, 40 + pin on head 3), with the Bedrock-interrupt path on for both PICs | section 4.4 and 4.9's level rule. On `tezro` the second PIC's level-source base is 0 against 16 for widget 15, and `bedrock-interrupts` is off on both PICs, so no level reaches a card behind widget 11 and the HAL's levels 32 to 47 are never driven (**observed**, as recorded in the check's notes on `tezro-two-pic-check`; QEMU's source was not re-read for this entry) | qtest on `tezro-ip53`: raise a pin on each PIC, read the Bedrock's pending bank, expect levels 16 + pin and 32 + pin (heads 2 and 3 by the HAL's order); then milestone 13's "interrupts arrive from both PICs" with a card in widget 11 head 0 |
| P14 | the QEMU names of a head's PCI bus say which NT bus it is, or a table beside the model maps one to the other | NT numbers heads in the HAL's order (bus 0 and 1 are widget 15's heads, 2 and 3 widget 11's; which head of widget 11 is bus 2 is a choice in `crates/pic`, **unknown** on hardware). QEMU's names carry the widget and head (`pic-pic-xio-f-head-0.0` for widget 15 head 0, **observed** in the Tezro and Origin 350 launch lines) and nothing of the NT number; widget 11's names have not been read (**unknown**) | list the buses of `tezro-ip53` (`info qtree`) and record each name against NT's bus in the notebook; then place an option card on widget 11 head 0 by name and expect the stage's "PIC head 2 device" line |
| P15 | widget 11's identity word reads as a PIC to the stage (part `0xd102` or `0xd112`, manufacturer `0x24`, revision 1 to 3) on both heads | the stage takes only widgets that answer as a PIC (section 3.3). That the model's second PIC answers so is **unknown**: nothing has run the stage against it | `tezro-two-pic-desktop`: its markers for "PIC head 2" and "PIC head 3" with ids `0x3d102049` and `0x3d112049`, and "second PIC at widget 11: PCI buses 2 and 3"; the check is on main, not yet run on a guest |
| P16 | QEMU's four-processor `origin350` leaves a restart-block layout the stage can describe, and the model's count of four is a model need, not a statement about a real Origin 350 | `origin350` needs four processors (**observed**, spike), and the stage describes up to four from the CPU-present registers. The stock PROM has **no ARCS restart block**: each processor gets a 0x100-byte launch block at node physical `0x2400 + 0x100 * slice` (go flag at +8, entry at +16, its complement at +24), read from the PROM image and **established** for the code, **inferred** for what the hardware does with it (chips `platforms/ip35/prom-restart-blocks.md`). The stage never reads them: the shim resets the node, so every processor re-enters the stage's reset vector and parks on the stage's own ARC restart blocks | `origin350-mp-prom-desktop` settles the stage's four blocks and has not passed. Still unknown: the PROM's launch-block contents seen from a running machine (a read-only dump at its monitor) |
| P17 | a trace that names the device, so the COM1 pattern check can show that `mode` changed a baud rate | the check `origin350-serial` (on main, not yet run on a guest) can show only that the divisors and baud rates appear in QEMU's trace. They also appear during the load-time loopback and the trace lines carry no device name, so the trace does not tell which UART's rate `mode` changed (**observed**, from the notes of the serial pattern check) | a QEMU trace line that names the device, which is a QEMU change we do not make here; with it, `origin350-serial` can match the rate on UART 1 after `mode` and before the first byte |

Stage 3 starts now on rule R as an approximation (decision 1). P1 to P5, P7 and P11 must hold before milestone 8's tests can pass; the rest before the milestone that uses them. P12 to P16 record gaps the first two-PIC Tezro run meets (milestone 13) and the four-processor Origin 350 (stage 5), and P17 one the COM1 pattern check meets; none blocks milestone 8. Where the model's answer would pass a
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
| 12 | 3 | BCM5701 and DMA order | `bcm570x.sys` passes ten of ten ICMP echoes each way through the user-mode network backend; the disk and network smoke tests run together under load with every swapper clear; a run with Device bit 19 set on the BCM5701's slot is shown to fail, so rule R's DMA half is tested both ways | L3 |
| 13 | 3 | Tezro, two PICs | `tezro-ip53` with PICs at widgets 11 and 15: the stage finds both, the HAL maps them with one wired pair, an option card in a widget 11 head is found, interrupts arrive from both PICs, and the TI bridge at head 0 device 2 is reported and left unscanned | L1, L3 |


## 9. Risks and unknowns

| # | Item | Rating | Effect | What settles it |
|---|---|---|---|---|
| 1 | Real IP35 hardware: a route to a little-endian CPU exists only if the Bedrock replays the flash mode word at a cold reset, and nothing shows it does | inferred (the writer is read in full; the replay is not shown, and a strap is not excluded) | the port is emulator-only until settled | a Bedrock or node-board specification, or a cold reset with a changed flash word (physical, by proposal to the owner only); an R14000 or R16000 manual stating Config bit 15 access |
| 2 | PIC little-endian lanes, configuration cycles and DMA | inferred (rule R, section 2.3); 64-bit phases and sub-word configuration unknown | stage 3 rests on an approximation | a PIC specification; the SN2 PROM's clear of bit 9, the IP35 PROM's set of it and SGI's Linux are read and give rule R, not a measurement (RE-1 and RE-2 are answered; the answer is that nothing more can be read) |
| 3 | XBridge configuration cycles and register offsets for a little-endian system (X4, X6), and 64-bit slot DMA (X5) | unknown / inferred | config reads, HAL init, head E DMA | read Tables 117, 120 to 123 and 128 to 132 as images; milestone 4 |
| 4 | The generic kernel path on R14000 and R16000: FrameMask on silicon, the exception-table slot, `lw` sign extension in `KeFillEntryTb` | unknown | wrong physical addresses or a mishandled exception | milestone 3; R14000 or R16000 documentation |
| 5 | Whether head E accepts option cards in the model | observed: accepted (ip35 notebook); the interrupts are commit `2b494d60f2a` | none for stage 1 | Q4 |
| 6 | NT 4.0 MIPS above 512 MiB of RAM | observed on the model: it uses up to 4091 MiB given a free block ending below 512 MiB, RAM past physical 4 GiB included; from 4092 MiB in all its default nonpaged pool size stops it 0x0A, and with `NonPagedPoolSize` set it ran with 8 GiB | the Onyx 350 loses the RAM past 4080 MiB unless the HAL bounds the pool | none; done in IP35-86 |
| 7 | ISP12160 microcode for hardware: QLogic's public image (10.04.42) is a later build than IRIX's and has not run on an IO9's chip | settled by the owner (decision 3); that it runs on silicon is expected, not observed | the miniport works on the model whatever the image; on hardware only if the public build runs | a run on an Origin 350; the licence notice carried with the driver |
| 8 | Bedrock entry widget on a real Origin 350 | unknown | interrupts and DMA aimed at the wrong widget on hardware | a published Origin 350 PROM trace or inventory |
| 9 | IP35 PROM boot-variable layout: the IP27's NVRAM table, revision 4 (observed on the model; see os-type section 11) | observed | variables live in a file, not where the PROM keeps them | settled on the model; real boards unread |
| 10 | The IOC4's UART and byte-bus registers on a little-endian CPU: `offset xor 3` against the model's plain offset (the layouts are established, the rule that fixes the lane inferred) | inferred | the console and clock read garbage or nothing on first run, or work on the model and fail on silicon | P3; the model's lane rule is changed (Q7) |
| 11 | The missing 32-bit direct window on a PCI-X head, on a head other than the IO9's (whose mode is conventional PCI in the one capture that prints it) | the register is established (widget status bit 33); the mode of a Tezro or Onyx 350 head other than the IO9's is unknown | DMA fails on an option bus of PCI-X cards though it passes on the model, which has no PCI-X | the HAL reads the bit and refuses to start DMA it cannot place (decision 6); P10 |
| 12 | The end-of-dispatch force: the model re-asserts held pins, the chip may not | inferred | a lost interrupt that only silicon shows | P7's test fails the other way too; the HAL always forces |
| 13 | The BCM5701's 64-bit data phases and whether the IO9 needs the B5 quirks (32-bit DMA reads, receive alignment in PCI-X) | unknown | descriptor and ring layout wrong on silicon | milestone 12; the page records the words IRIX programs and the quirks the public drivers apply |
| 14 | What is behind the Tezro's TI bridge (most likely the tower's audio, inferred), widget 0's part on a Tezro, and whether a one-processor Tezro has one PIC (inferred) or two | unknown / inferred | the second PIC and the tower's audio are unreachable or misplaced | a verbose PROM capture of a Tezro, or an IRIX `/hw` listing; stage reads identities instead of assuming |
| 15 | Whether the memory-configuration reduction of section 6.4 is enough: the PROM never brings up bank 0 alone and no source says which of its steps are required | unknown; the PROM's order is the shortest known-good one | the stage's start works on the model and hangs on silicon | a Bedrock memory-controller specification, or a trace of a real node's first accesses; the stage claims no more than the model |

## 10. What is shared and what is new

| Part | Shared with OrigiNT as is | Changed for IP35 | New |
|---|---|---|---|
| Shared HAL base (`hal-common`, `nt-bindings`, toolchain) | all | | |
| Hardware access (`ip27hw`) | backend, recorder, KX window, TLB mapper, rule checks | split into a crate both ports use plus per-platform register names | Bedrock, XBridge and PIC register layers |
| HAL: exports, IRQL tables, clock ISR, caches, DMA adapter, window allocator, IOC3 UART and RTC, restart block SMP | yes | refill extension gains the generic-template word list; interrupt sources; restart register | FrameMask and TLB count writes; IOC4 demultiplexer, UART and RTC base |
| `originfb.sys`, IOC3 keyboard driver | yes | keyboard driver gains an IOC4 chip backend in `ps2port` | |
| devarc ARC core | yes | | none: the NT ARC stage replaced the board layer (section 6.1) |
| NT ARC stage (`ntarc` `ip35`) | the ARC calls, ECOFF loader, FAT and ISO readers | the Origin 300 constants become a board table | the PIC rows: IOC4 console, PIC bring-up, ISP12160 probe; the `qlogic-isp` chip crate shared with the miniport |
| Drivers | | | `ql12160.sys`; `ioc4kbd.sys`, `ioc4ser.sys`; later IOC3 Ethernet (also wanted by OrigiNT) and `bcm570x.sys` (section 5.6); names settled by the owner |
| QEMU | Bridge change as the pattern | restart properties extended (Q1, landed) | XBridge and PIC little-endian modes (Q2, Q5); IOC4 lanes (Q7); option slots (Q4); the BCM5701's revision and a bridge model (Q8, Q9) |

## 11. Sources and exposure

Read: the [plan](../plan.md); the [OrigiNT](origint-nt-platform.md), [windo2](windo2-nt-platform.md) and [O2
little-endian](o2-little-endian.md) designs; the IP35 and IP27 feasibility notes; the IP35 and Origin 200 spikes; the
[requirements note](../research/nt4-mips-requirements.md); the [OrigiNT notebook](../notebooks/origint.md) and the
shared notebook. QEMU `bee53b3eb8f`: `ip27.rst`, `ip35.rst`, `ip53.rst`, `hardware/{bedrock,xbridge,pic,bridge,ioc4,
qlogic-isp}.rst`, and `sn-machine.c` and `target/mips/cpu-defs.c.inc` for the restart property and FrameMask. The
unpublished PIC datasheet note and its CPU word view amendment. The NT 4.0 Workstation CD's `MIPS\` directory listing. The
XBridge spec is cited through the IP35 spike's reading, not re-read here. No IRIX source, restricted software store,
leaked Windows source or Windows Research Kernel was opened. Sections 4 to 8 are design written before the runs; the status pages and the notebook record what has run.

For the PIC machines (2026-11-24) the design also read the reverse-engineering repositories `chips` (`5be6baeb`) and `sysco`
(`e83d547`): in `chips` the pages `devices/{pic,pic1,ioc4,isp12160,
isp1040,bcm5704,ds1744,crosstalk,shub_ii}`, `platforms/sn2/io9-board.md`, `platforms/ip35/{origin300-head-e-option-slots,
prom-console-input,prom-tod-clock}.md` and the questions named in section 3.3 and `ip35-prom-memory-bank-config.md`; QEMU
`ef0dfe233d2`: `pic.rst`, `ip53.rst`, `ioc4.rst`, `running-ip53.rst`, `hw/pci-host/sgi-pic.c` (the reserved-slot mask) and
`tests/qtest/sgi-pic-test.c` (device placement). `sysco` holds the L1 and nothing on the PIC, IOC4 or IO9. The `kudzu` repository was not read, so what it records about the IRIX Broadcom driver and the IOC clock reaches this design
only through `chips` (RE-8, RE-9).  Facts are restated in our own words with their `chips` grades, and no decompiled output,
diagnostic table or vendor-internal identifier is reproduced. QEMU was read, not launched: the slot-5 finding comes from the
model's source and qtests.

The 2026-11-25 fold read, in `chips` at `3381d666` (each topic
at the reviewed commit named where used) `devices/{pic,ioc4,isp12160,bcm5701,lucent_ohci}` and `platforms/ip35/{reset-mode-bits,
pic-option-connector-map,tezro-widgets,pic-alias-big-window,prom-memory-bringup,usb-ohci}.md` with `software/firmware/byte-order.md`. The reviews are the graphics reverse-engineering notes'; the pages' sources were not re-checked here.

## 12. Reverse-engineering requests

All fourteen were answered on 2026-11-25 and reviewed; the answers are folded into the sections named, and each line says
what is still open. The commits are in `chips`: `69a99653` (RE-4, RE-12, RE-13), `3381d666` (RE-2, RE-5, RE-6, RE-11), `5577ffe4` (RE-3, RE-7, RE-8, RE-9,
RE-10, RE-14) and `348a7751` (RE-1). USB, which was not asked, is `0b4d0baf`.

| # | Ask | Status |
|---|---|---|
| RE-1 | Any host byte-order control in the Bedrock or crossbar, and what sets the CPU's mode bits on IP35 | **Answered**, `348a7751` (section 2.1). Open: the replay of the flash word, and an unnamed control |
| RE-2 | State the PIC's `sys_end` | **Answered**, `3381d666` (section 2.3). Open: a PIC specification |
| RE-3 | The IOC4 on a little-endian host | **Answered**, `5577ffe4` (section 4.9). Open: the xor on silicon |
| RE-4 | The PIC machines' connector map and how a Bedrock reaches the aliases | **Answered**, `69a99653` (section 3.3). Open: the second Tezro PIC's heads, INTB and INTD wiring, the Onyx 350's guide |
| RE-5 | Which PCI mode each head runs and where software reads it | **Answered**, `3381d666` (sections 3.3, 4.6). Open: the mode of a Tezro or Onyx 350 head other than the IO9's, the chip's sensing, whether status bits 35:34 duplicate Control 5:4 |
| RE-6 | The direct-map values and the 64-bit direct attributes | **Answered**, `3381d666` (section 4.6). Open: what bit 58 does, the byte positions under swap, an IP53 kernel |
| RE-7 | An ISP12160 host-register unit and the microcode licence | **Answered**, `5577ffe4` (section 5.1, decision 3). Open: every reset value, the meanings of set-PCI-control and set-system-parameter, and the clock-rate unit |
| RE-8 | A BCM5701 page | **Answered**, `5577ffe4` (section 5.4). Open: the 64-bit data phases, the subsystem id on the IO9, which B5 quirks the IO9 needs |
| RE-9 | The IO9 NVRAM and clock | **Answered**, `5577ffe4` (section 4.9). Open: the part |
| RE-10 | The IOC4 UART input clock | **Answered**, `5577ffe4` (section 4.9). Open: the IO9 bus's speed code and the meaning of codes other than 0 |
| RE-11 | A PIC pin's destination word for a Bedrock target | **Answered**, `3381d666` (section 4.4, P11). Open: bits 63:56, the data word the PIC sends, the level range IRIX picks from, the widget destination register's layout |
| RE-12 | Tezro widgets | **Answered**, `69a99653` (section 3.3). Open: widget 0's part, the second PIC's part and crossbar, the one-processor PIC count, what the TI bridge carries |
| RE-13 | The shortest memory-configuration sequence | **Answered**, `69a99653` (section 6.4). Open: which steps silicon requires |
| RE-14 | Which OpenBSD files drive the IOC4 | **Answered**, `5577ffe4` (section 5.6): `iof(4)` and its children; NetBSD has none |

## 13. Decisions

Naming goes to the owner. The settled decisions (2026-11-25, and the names on 2026-11-26) come first; the rest are leans.

**Settled.**

1. **Build stage 3 on rule R, as an approximation, now,** with the reverse engineering that could confirm it as soon as possible. The PIC machines are emulator-only (as Octane's alias is) until
   RE-1 and RE-2 or a specification change the rating. Their little-endian behaviour stays **inferred** and the model's version of it is labelled an **approximation** on the QEMU page.
2. **Names.** Crates: `pic`, `qlogic-isp` (module `qlogic_isp`) and `bcm570x`, beside `ioc4`. Drivers: `ql12160.sys`, `bcm570x.sys`, `ioc4kbd.sys` and `ioc4ser.sys`. The USB host driver stays `usbohci.sys`. The platform identifier (`SGI-IP35` plus a board id) is the one name still a proposal.
3. **ISP12160 microcode: ship QLogic's public firmware, not IRIX's.** The BSD-3-licensed 12160 image from `linux-firmware` (`qlogic/12160.bin`, version 10.04.42), with its licence notice reproduced in the driver's documentation (section 5.1). IRIX's image is not
   used and not copied from the user's media for this part.
6. **PCI-X.** Conventional PCI first, with the HAL reading widget status bit 33 of each head and refusing DMA it cannot place (section 3.3).
8. **One HAL for the XBridge and PIC families,** named like the PROM (`ip35`), with a model id per board in the platform block.

**Open, with leans.**

4. **Order within stage 3.** Origin 350 and one-processor Tezro first, the two-PIC Tezro last, the Onyx 350 following the Origin 350.
5. **Does the IOC4's ATA channel stay out?** It needs a driver that does not exist on the CD, a model that does not implement
   it and the IOC4's descriptor DMA, whose byte order is the least settled. Lean: out, until a disk or DVD on that channel
   is wanted. This decision stays open.
7. **A physical read.** `chips` records a one-read test of Device bit 19 on the Origin 350. This design proposes none; the
   rules need your agreement to any proposal, and rule R does not depend on it for the model.
