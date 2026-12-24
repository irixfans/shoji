# Windows NT 4.0 for MIPS on IP27 (Origin 200, Origin 2000, Onyx2): feasibility

Status: research note, unreviewed. Nothing was built, booted or tested for it.
It reads manuals, datasheets, QEMU manual pages, public Linux sources and the
shipped IP27 PROM 6.156 (static reading through `<run-tool> disasm`). What
the NT kernel itself needs (R10000 support, TLB and cache code, fixed
entries) is the sibling kernel study's subject and is only flagged here.

Ratings: **established** (a published specification states it), **observed**
(a capture or a reading of a shipped binary shows it), **software
expectation** (a public driver or manual page assumes it), **inferred**
(follows from cited facts, nobody states it), **unknown**.

Revisions: the run tool; QEMU `origin/sgi-origami` `31bd5b20a13`.
The reverse-engineering roots under the the reverse-engineering effort scratch directory were
not git checkouts and held no IP27 readings, so no repository commit is cited
from them.

## Verdict

**Plausible with named conditions, in the emulator only. Not established, and
likely blocked, on a real Origin.** The first-pass verdict ("not plausible")
rested on the address map; that part does not hold. The real obstacle is byte
order.

What the earlier verdict got right and wrong:

| Earlier claim | Result |
|---|---|
| Devices sit far above what fixed segments map | Half true. Node 0 RAM and the boot flash are in KSEG0/KSEG1. Hub, XIO and I/O are not, but every one of them sits below 4 GiB in node 0, so a mapped TLB page reaches it. Section 2. |
| Needs XKPHYS for the 0x92.../0x94... spaces | False. A TLB entry carries the same two-bit attribute and puts the same bus transaction on SysAD. Section 2. |
| I/O goes through XIO widgets | True and irrelevant: it is address arithmetic plus Bridge setup, the same for a HAL as for any driver. |
| PROM is big-endian 64-bit | True and decisive. It cannot be called after the CPU is little-endian, so the "shim" becomes a firmware. Sections 1 and 6. |
| It is an NT port, not a HAL | Overstated for the platform. The platform work is a HAL, miniport drivers and an ARC layer; kernel support for the R10000 is the open question and belongs to the kernel study. |

Conditions for "plausible":

1. A cold reset that comes up little-endian and starts code the shim controls.
   In the emulator the machine model owns the mode bits, so this is a model
   decision. On hardware who drives the bits is **unknown**.
2. A reset-vector stub that runs under either byte order (or a replaced
   flash image). The PROM's reset vector is flash and flash is big-endian.
3. A little-endian ARC 1.2 layer written new: the PROM's ARCS is the 64-bit
   variant and is gone after the switch.
4. A HAL, an IOC3 or substitute NIC driver, console and video choices
   (section 2).
5. The emulator's Bridge, Hub and IOC3 models gain a little-endian-system
   mode (section 5).

## Hard blockers

| # | Blocker | Basis |
|---|---|---|
| B1 | Kernel-mode byte order is sampled from SysAD at cold reset; software cannot change it. Who drives the bits on an IP27 node is **unknown**. | 1.1, 1.2 |
| B2 | Every reset lands in node flash at physical `0x1fc00000`, which holds big-endian code. No software-only path restarts a CPU little-endian. | 1.3 |
| B3 | After the switch the PROM is unusable, so the shim needs its own disk, console and timer drivers and a 32-bit little-endian ARC. | 6 |
| B4 | Memory written by big-endian code or DMA reads back with each 8-byte group reversed from a little-endian CPU. Manageable but must be designed in. | 1.5 |

Not blockers: address reachability, interrupts, timers, DMA coherence.

## 1. Byte order at reset

### 1.1 Where the mode bits come from

| Fact | Rating | Source |
|---|---|---|
| The R10000 loads a 25-bit mode word from SysAD[24:0] during power-on or cold reset while SysGnt* is asserted; it becomes Config bits 24:0. Bit 15 (MemEnd) selects endianness: 0 little, 1 big. A soft reset preserves the bits. | established | R10000 manual v2.0 printed p. 164-165 (Table 8-1), p. 256 (Config) |
| Valid byte lanes depend on MemEnd: a byte at address mod 8 = 1 uses SysAD[15:8] little-endian and SysAD[55:48] big-endian. | established | R10000 manual p. 104 |
| The stock word `0x1211a785` has bit 15 set (big-endian), K0 = 5, SS = 1. The little-endian twin is `0x12112785`. | established (arithmetic on the manual's fields; word from the shipped PROM) | PROM 6.156 config block at flash `0x64`, the unpublished `firmware-structures` datasheet note |
| The stock PROM reads the flash word at `0x10000064`, writes it to Config, reads Config back and requires bits 15:0, then bits 24:16, to equal the flash word; a difference writes progress code `0xb4` and halts the processor. | observed (decoded again here at `0x1fc00c20`-`0x1fc00d88` in the 6.156 payload; same account as the unpublished `origin2000-cpu-reset-mode` datasheet note) | shipped PROM |
| Which agent on the node board drives SysAD at reset (Hub, a PIMM-resident record, straps, the flash word) | **unknown** | No public source states it. The PIMM carries a DS2505-compatible identity record (the unpublished `hub-onewire` datasheet note); no mode bits are recorded in it. |
| The flash word is a copy that must match the hardware: the IO6 and IRIX `flash` commands "reconfigure" PROM images to the node, and copying one node's PROM to a node with a different cache size or clock is warned against. | software expectation | IP27 PROM Technical Reference 108-0170-001, printed p. 4-34 |
| The model treats the word as a board input, supplied separately to the CPU and to the flash block. | observed (model) | QEMU `sgi-origami` `docs/system/mips/sgi/ip27.rst`, "Processor reset mode"; `hw/mips/sgi/sn0.c` sets `big-endian` true on every CPU |

Reading: the comparison in the PROM exists because the flash copy and the
hardware-driven bits can differ, which favours a hardware source independent
of flash (**inferred**). If so, software cannot change it by editing the flash
word. If the Hub reads the flash word to drive reset, editing it would work.
The two readings cannot be told apart from public material.

### 1.2 Can running software change the byte order?

| Mechanism | Result | Rating |
|---|---|---|
| Status.RE (reverse endian) | Reverses User mode only (Status "valid in User mode"). The NT kernel runs in kernel mode. | established, R10000 manual p. 247 |
| Write Config.BE | The manual lists bits 24:0 as reset-sampled and says nothing that makes BE writable. The model changes only K0 on a Config write. The PROM's own write-and-compare cannot discriminate. | **unknown** for silicon; inferred read-only |
| `PI_SOFTRESET` (soft reset to enabled processors) | Soft reset preserves the mode bits. | established (manual) for the CPU rule; Hub register: software expectation |
| `PI_CPU_ENABLE_A/_B` clear then set | Halts and releases a processor. Whether release re-runs the reset sequence with mode bits reloaded is unknown. The PROM clears the partner's enable on its failure tail and never releases it. | **unknown** ("Effect on the hardware: unknown", the unpublished `hub-processor-interface` datasheet note, hold-point table row 4) |
| `NI_PORT_RESET` bit 0 (whole-Hub reset) | The stock PROM stores `0x81` there on its first cold pass and restarts; Linux's reboot stores the same bits. Both restart the PROM through the reset vector. That mode bits are reloaded is the natural reading. | restart: observed and software expectation; reload: inferred |
| Slave launch (launch block plus `PI_INT_PEND_MOD` poke) | Calls a function address in the parked processor; no reset occurs. | established, same datasheet, "Slave launch" |
| System controller (`rst`) | Cold-starts a module; which reset entry the CPU sees is unknown. | **unknown**, ip27.rst "Power and reset domains" |

So: **no software-only mechanism changes kernel-mode byte order.** The only
path is a cold reset that reloads the bits, and then the question of what
supplies them (1.1) decides everything.

On a single-CPU node a processor cannot release itself after clearing its own
enable. A two-CPU node could have the partner do it, but the PROM's partner
protocol would have to be left intact. The Hub-wide reset is the only
single-CPU route.

### 1.3 Restarting little-endian: what must change

A cold reset begins at `0xffffffffbfc00000`, node-local physical
`0x1fc00000`, which the Hub serves from node flash. Without reflashing, the
only escape is a Hub setting that redirects the reset window to RAM. The
memory-directory configuration register carries the flash timing, and the rule
that picks flash over RAM at that offset is "not fully documented"
(the unpublished `origin2000-firmware-configuration` research note).
Redirection is **unknown**.

With a flash change:

- The node flash holds 14 firmware sectors of 64 KiB (917,504 bytes) and two
  sectors for environment and log (PROM Technical Reference printed p. 2-3).
  The 6.156 payload is 908,752 bytes, leaving 8,752 spare bytes. A stub fits;
  a firmware does not, so everything else must load from disk or BaseIO.
- A first word that decodes as a branch under both byte orders is possible
  (`beq $0,$0,+16` is `0x10000010`, a byte palindrome). The stub must
  distinguish byte order, branch to the original entry under big-endian and to
  shim code under little-endian. **inferred** (instruction encoding); not
  tested.
- The first sector holds the reset vector. A power loss during its erase
  leaves the node unbootable. A single-node Origin 200 has no second node to
  reflash it. An Origin 2000 with a second node could use the PROM's flash-a-
  neighbour command (108-0170-001 printed p. 4-34).
- The stock check `0xb4` halts the node if the flash word and Config
  disagree, so any edit of the flash word must agree with whatever drives the
  bits.

Risk: high on real hardware (unrecoverable single node), none in the emulator
(the flash is a file).

### 1.4 What survives a restart

A Hub reset clears the Hub's registers, including the memory configuration,
cached-alias size and II (XIO) configuration. The stock PROM re-initialises
memory and directory on its second pass for that reason (observed, Hub
processor interface datasheet). A shim that takes the little-endian restart
through a Hub reset therefore has to redo the PROM's memory, directory and
Hub setup: that is replacing the PROM. A CPU-only cold reset would keep the
setup, but no such reset is known (1.2).

### 1.5 Memory byte order after the switch

All agents share doubleword lanes. A byte at address `8k+j` is lane `7-j`
for a big-endian CPU and lane `j` for a little-endian CPU (manual p. 104).
Anything a big-endian agent put in RAM (the PROM's disk reads, the shim's
copies) is read by the little-endian CPU with each aligned 8-byte group
reversed. A loaded image must be written doubleword-swapped before the
switch, or a loader must swap after. Same for the flash: the config block
fields read by a little-endian CPU at the same address need `address ^ 7`
for bytes and a swap for words. **inferred** from the manual's lane rule;
the Hub's actual assembly of lanes from the byte-wide flash is **unknown**.
Dirty cache lines must be written back before the reset; a stale
translation block in the emulator is a separate hazard (section 5).

## 2. Memory and I/O reachability

### 2.1 M mode map, node 0

| Item | Value | Rating |
|---|---|---|
| Physical address | 40 bits. Node number is bits 39:32 (M mode), so node 0 owns physical `0` to `0xffff_ffff`. | software expectation (Linux `asm/sn/sn0/addrs.h`, OpenBSD `hub.h`); mode read from a Hub status bit, two real Origin 200 captures report M mode |
| Uncached attribute | Two bits on SysAD[59:58]. Unmapped: from VA[58:57]. Mapped: from the TLB UC field (EntryLo bits 63:62). | established, R10000 manual p. 153, p. 239-240 |
| Attribute meaning | 0 Hub special, 1 I/O, 2 memory special, 3 uncached memory. | software expectation (Linux `mach-ip27/spaces.h` states 3; the rest follow the base constants) |
| Node RAM | Bank n at `n × 512 MiB`; eight banks on IP27, four on the Origin 200's IP29. KSEG0/KSEG1 reach physical `0` to `0x1fff_ffff`, which is bank 0 only. | software expectation / established (segment sizes) |
| Boot flash | Physical `0x1fc00000` (reset vector) in memory space; also Hub special `0x1000_0000` (own) and `0x3000_0000` (named node). | software expectation, the unpublished `address-map` datasheet note, QEMU `sgi-origami` `docs/system/mips/sgi/prom-image.rst` |
| Hub registers | I/O space `0x0100_0000` (own node, node field zero), `0x0180_0000` (named node), 8 MiB. | software expectation |
| Widget small windows | I/O space, widget × 16 MiB. Origin 200: the Bridge answers every window except widget 1; firmware numbers it widget 8, so its face is at physical `0x0800_0000`. Origin 2000/Onyx2: each widget number reaches that port of the Crossbow. | established (Origin 200 topology, 007-3708-002 p. 6-7); software expectation (addresses) |
| Big windows | I/O space `0x2000_0000` + n × 512 MiB, n 0 to 6. | software expectation |
| Origin 200 console | `0x9200_0000_0862_0178` = widget 8 + IOC3 window + SuperIO offset. | observed (instrumented kernel dump of a real Origin 200, the unpublished `address-composition` note) |

### 2.2 Reachability by a 32-bit kernel

| Target | Route | Result |
|---|---|---|
| Node RAM, bank 0 | KSEG0 cached (algorithm from Config K0, 5 from the stock word) or KSEG1 uncached | reachable. A compatibility-segment address has VA[58:57] = 11, so its uncached attribute is 3, memory. Established by the manual's segment definition (bits 61:31 all one). |
| RAM above 512 MiB | TLB, cached | reachable by PFN: node 0 stays below 4 GiB. A node whose NASID is not 0 needs the node bits in the physical address or the Hub's cached alias (at most 64 MiB, `PI_CALIAS_SIZE`); **inferred** from the Hub page. |
| Boot flash, config block | KSEG1 `0xbfc00000` | reachable (attribute 3, memory space). Established as the reset path. |
| Hub registers, widget windows, Bridge, IOC3, ISP1040 | **TLB entry, C = 2 (uncached), UC = 1** on physical `0x0100_0000...` or `0x0800_0000...` | same SysAD transaction as `0x9200...` xkphys. **Established for the mechanism** (p. 153, p. 239-240); not yet exercised on any model run. |
| Hub special (own uncached memory, flash views) | TLB entry, UC = 0 | as above |
| KSEG1 to a widget | no | A compatibility address cannot carry attribute 1. A real-hardware observation (Linux probing IOC3 through a compatibility address on a single-node machine) contradicts this and is unexplained; **unknown**, and the TLB route does not depend on it (the unpublished `compatibility-segment-routing` note). |

How a 32-bit kernel programs UC: EntryLo bits 63:62 "cannot be masked or
initialized in 32-bit User or Supervisor modes. In 32-bit Kernel mode, MIPS III
is enabled and 64-bit operations are always available to program the UC bits"
(manual p. 240; p. 317: kernel mode, all instructions always valid). So a HAL
can use `dmtc0` on EntryLo with KX = 0 (**established**). Section 6.23 says
"64-bit mode"; the two statements are reconciled by p. 240's explicit kernel
case, and the test below checks it.

What this implies for NT (**inferred**, NT behaviour not checked):

- A 32-bit `mtc0` produces UC bits that are copies of bit 31 or zero; the
  manual does not say which. Either way UC = 1 cannot come from NT's ordinary
  refill. The HAL needs wired entries it loads itself with `dmtc0`. A 16 MiB
  page (PageMask supports it) covers a Bridge face or the Hub window per
  entry pair, so two to four wired entries are enough.
- Whether NT's fixed-entry and TLB-flush code leaves HAL wired entries alone
  is a kernel question for the sibling study.
- Briefly setting Status.KX and using xkphys is also possible (kernel mode,
  KX = 1, `ld`/`sd` on `0x92...`). With KX set a TLB miss uses the XTLB refill
  vector (`0x80000080`), which NT does not install, so the window needs
  interrupts off and no mapped access inside it. Workable for a few
  bring-up accesses, slow and fragile for a NIC. **inferred** from R10000
  manual p. 317 (KX) and its XTLB refill vector table.
- Rejected: KSEG1-only I/O (cannot carry attribute 1) and KX permanently set
  (breaks NT's refill).

### 2.3 Devices NT needs

Origin 200 (IP29 board, QEMU `sgi-origami` `docs/system/mips/sgi/hardware/baseio.rst`):

| Function | Part and placement | NT status |
|---|---|---|
| Interrupt controller, time base | Hub: `PI_INT_PEND0/1`, per-CPU masks, comparators at `0x0100_0000` | New HAL code. Section 4. |
| Real-time clock (calendar) | M48T35 Timekeeper on the IOC3 byte bus | New HAL code; the Hub counter is a counter, not a calendar. |
| Crossbow | None on the Origin 200 (Hub links straight to the Bridge). On the Origin 2000 and Onyx2, per-widget setup of port credits and arbitration is left as the PROM set it. | none needed beyond leaving the PROM's setup |
| Bridge | rev 4, widget 8. Eight PCI slots, device windows 2 MiB (0, 1) and 1 MiB (2 to 7). DMA through direct or translated windows. | New HAL code: window, interrupt-routing and DMA-map registers. |
| IOC3 (device 2) | Two 16550-compatible serial ports (byte-wide, stride 1, SuperIO window), PS/2 keyboard and mouse controller (not an i8042 register file), Ethernet MAC, parallel, one-wire. | Serial: NT's serial driver can use a memory-mapped 16550 with configuration. Keyboard and mouse: no matching driver. Ethernet: no NT driver. **unknown** (not searched). |
| SCSI | Two ISP1040 (devices 0, 1, PCI revision 5). | A QLogic ISP1040 miniport exists for NT on some platforms; whether the MIPS tree has it is **unknown**. Bridge placement composes with its driver in a little-endian system (3). |
| Console | Serial. No graphics on the Origin 200 or a plain Origin 2000. Onyx2 graphics (InfiniteReality) have no NT path. | A framebuffer needs a PCI VGA-class card in an option slot (Origin 200 devices 5 to 7, QEMU `sgi-origami` `docs/system/mips/sgi/ip27.rst`); firmware-less VGA bring-up on a non-x86 host is **unknown**. In the emulator a PCI VGA model would do. |

Origin 2000 BaseIO adds XIO-card variants (`io6`, `io6g`): same Bridge and
IOC3; keyboard and mouse only on the Onyx2 BaseIO-G.

## 3. Device byte order and Bridge swapping

| Fact | Rating | Source |
|---|---|---|
| The Bridge has a system-endianness control bit: Control register bit 9 `SYS_END`, reset 1, "1 = Big, 0 = Little". | established | Bridge ASIC spec rev 4.0, Table 11 |
| Appendix A.2 gives PIO tables for a little-endian SysAD, with and without byte swap, for 32-bit and 64-bit PCI devices (Tables 81-96, pp. 140-148). The "no swap" word case is the natural mapping. | established | same, A.2 |
| Crosstalk data sections are endian independent; byte numbering inverts with the system's byte order. The Bridge's DMA word ordering follows the same control ("if Crosstalk is little endian, bit[31:0] is the low addressed word"). | established | same, p. 87, p. 99 |
| The model "stores" bit 9 and "always places bytes for a big-endian system". | observed (model) | QEMU `sgi-origami` `docs/system/mips/sgi/hardware/bridge.rst` |
| Whether the IP29 or BaseIO Bridge (rev 4) works as the spec says in little-endian system mode on a real node | **unknown** (no capture) | |
| Hub registers are 64-bit. A 64-bit access carries the same numeric value under either byte order; only sub-doubleword accesses differ in lane. A little-endian CPU's 32-bit access to the low half is at offset 0, not 4. Whether the Hub accepts narrow accesses to its register file at all is not stated; IRIX-style code uses 64-bit. | inferred (manual lane rule); Hub narrow-access behaviour unknown | R10000 manual p. 104; QEMU `sgi-origami` `docs/system/mips/sgi/hardware/hub.rst` |
| IOC3 and ISP1040 are little-endian PCI parts; they need no swap when the Bridge is in little-endian system mode with the per-device swap bits clear. IRIX on the big-endian system uses swap-set (byte-stream) windows. | inferred | the unpublished `bridge` datasheet note, DMA byte order sections; spec A.2 |

So the platform has a little-endian provision at the Bridge. It does not
remove the ordering problem of 1.3: the Bridge control bit has to be written
before the CPU comes up little-endian, with no big-endian PROM service called
in between.

## 4. Interrupts, timers, coherence, NUMA

| Topic | Finding | Rating |
|---|---|---|
| Interrupts | Two 64-bit pending banks, per-processor masks; Bridge interrupts arrive as XIO writes into `PI_INT_PEND_MOD`; four Hub levels feed Cause IP2-IP5 in the model, matching Linux and OpenBSD. NT's HAL maps Hub bank bits to IRQLs by its own policy. | software expectation (QEMU `sgi-origami` `docs/system/mips/sgi/hardware/hub.rst`) |
| Timers | CP0 Count (every other PClk) and Compare give IP7 (R10000 manual, CP0 chapter); the Hub real-time counter runs at 1.25 MHz (config block field) with per-CPU comparators. The processor clock is in the config block. | established / software expectation |
| DMA coherence | Linux IP27 does not select non-coherent DMA, so SN0 DMA is cache-coherent for it. NT's HAL flushes anyway; harmless. The R10000 speculates, so a post-DMA invalidate is wise (manual chapter 1, printed pp. 23-24, on speculative refills and noncoherent DMA). | software expectation |
| Cache algorithm | The stock word sets K0 = 5 (coherent exclusive on write). NT uses its own per-page algorithms in PTEs (non-coherent 3 or uncached 2 on R4000). How the Hub treats a non-coherent block read to directory-tracked memory is **unknown**; the Hub datasheets say nothing. | unknown |
| NUMA | Single node: no remote traffic. The directory still tracks coherent lines. Node 0 should be NASID 0, or KSEG0 reach beyond the cached alias needs node bits. | inferred |
| Processor B | PROM leaves processor B in its slave loop (big-endian code polling memory and the pending bit). Clear `PI_CPU_ENABLE_B` first, as the PROM itself does. | observed (decode) |
| LL/SC | Linux selects an R10000 LL/SC workaround; the stock board's R10000 is revision 2.6 (PRId `0x0926`). NT's interlocked sequences may meet the erratum. | software expectation (Linux Kconfig `WAR_R10000_LLSC`); NT effect unknown |
| R4000-isms in NT | Cache-index operations, the PRId check and the FPU mode are R4000 assumptions the kernel study should check. | unknown |

## 5. Emulator side

QEMU `origin/sgi-origami` at `31bd5b20a13`.

| Item | Finding | Rating |
|---|---|---|
| Translator byte order | MIPS memory operations take their endianness from the running CPU's Config0.BE (`disas_is_bigendian`, `mo_endian`). A single mips64 binary can run a little-endian CPU if the CPU is reset with BE clear. | observed (source) |
| CPU properties | `big-endian` and `reset-mode` exist; the R10000 model refuses a reset-mode BE bit that disagrees with `big-endian`. `sn0.c` sets `big-endian` true unconditionally. | observed |
| Build gating | `SGI_SN0` has `depends on MIPS64 && TARGET_BIG_ENDIAN`; mips64el builds do not include it. Translator-level LE needs no mips64el build; the dependency is the gate. | observed (`hw/mips/Kconfig`) |
| MTTCG | Advertised for the big-endian mips64 binary only (`TARGET_BIG_ENDIAN`); the little-endian target is round-robin. Single-CPU NT does not need it. | observed |
| Device regions | `DEVICE_BIG_ENDIAN` is declared in `sgi-hub.c` (8 regions), `sgi-xbow.c` (6), `sgi-ioc3.c` (7), `qlogic-isp.c` (1), `sgi-bridge.c` (13) and `sn0.c` (3). QEMU's memory core byte-swaps a big-endian device region for a little-endian CPU, which models a big-endian byte bus. The silicon passes the doubleword on SysAD lanes. For 64-bit registers the two differ by a swap: a 64-bit store to a Hub register from a little-endian CPU would arrive byte-reversed. These regions need lane-based placement for a little-endian CPU. | observed (declarations); effect inferred |
| Bridge | "always places bytes for a big-endian system"; `SYS_END` is stored only. A little-endian system mode needs spec Appendix A.2 for PIO and the DMA word order of p. 99. | observed |
| Translation blocks | The translation-block key carries hflags, not Config0.BE. A cold reset that changes BE must flush translated blocks or the reset vector reuses the big-endian translation. | inferred (source reading; not run) |
| TLB UC attribute | The model drives UC from EntryLo for mapped uncached pages and from VA[58:57] for xkphys; compatibility segments give attribute 3. | observed (r10000.rst) |
| Reset path | A model-only mode-bit reload on a software write would invent hardware behaviour. The faithful alternatives: a machine property selecting little-endian from the first reset (the PROM cannot run), or a documented software reset trigger once hardware evidence exists. | policy (project rule) |
| Memory | OpenBSD runs the Origin 200 only to 128 MiB, "because the model does not back an installed guest's memory map correctly above that size"; relevant to any NT RAM above that. | observed (running-ip27.rst) |
| Loader | Machines refuse `-kernel`; a payload reaches the guest through the PROM's netboot or a disk. Big-endian Linux and OpenBSD load that way. | observed |

## 6. The PROM and what the shim depends on

Stages and their outputs (**observed**: the unpublished `11-firmware-and-boot-entry` research note, the unpublished `firmware-structures` datasheet note, and a decode of 6.156):

| Stage | Does | Shim relies on |
|---|---|---|
| IP27 PROM, node flash | Mode-word check; cache and memory init; directory init; Hub and XIO setup; Crossbow and Bridge configuration; node memory layout at fixed offsets: SPB `0x1000`, KLDIR `0x2000`, launch blocks `0x2400`, ARCS vectors `0x2800`/`0x2c00`, KLCONFIG `0x4000`, GDA `0x11000`; parks the other CPU in a launch loop | Whatever it left in Hub, Bridge, Crossbow and PCI config space |
| IO6 PROM (BaseIO flash on the Origin 2000; embedded copy on the Origin 200) | ARCS64: SPB version 64 with 8-byte pointers, console, environment, disk and network load | Load, memory descriptors, configuration tree, environment, time |
| ARCS load of the shim | Loads a big-endian ELF64 from the volume header or network | Observed for Linux (netboot) and OpenBSD; a shim is the same shape |

The ARC standard for MIPS is little-endian with a 32-bit SPB at physical
`0x1000` and little-endian COFF (ARC spec 1.2 p. 51 and the endian clauses;
**established**). The PROM places an SPB at the same address in the 64-bit
variant, so NT's osloader cannot call it even before any switch. The shim
therefore builds a new 32-bit little-endian ARC environment and, once the CPU
is reset, cannot call anything in the PROM.

Practical chain for the owner's preference, step by step:

| Step | Needs | Rating |
|---|---|---|
| Stock PROM boots to the monitor | exists in the emulator | observed |
| PROM loads big-endian shim from disk | exists (Linux, OpenBSD) | observed |
| Shim collects memory map, configuration tree, environment, time through ARCS | ARCS64 calls | software expectation |
| Shim loads osloader, kernel, HAL, drivers, hives from disk into RAM, doubleword-swapped | its own use of PROM disk I/O before the switch | inferred |
| Shim writes back caches, parks processor B, writes Bridge `SYS_END` = 0, triggers a cold reset | reset path with LE mode bits, flash stub | **blocked on 1.1 to 1.3** |
| Little-endian stub starts the little-endian shim, which sets Status/Config, wired TLB entries, ARC vectors and enters osloader | new code | n/a |
| osloader loads the kernel; HAL initialises Hub, Bridge, IOC3, SCSI, timers | new HAL | n/a |

What a little-endian port of SGI's PROM would involve (not done): the source
is the restricted IRIX tree, which this project's rules bar from our work, so
it is unavailable by rule, not only by effort. Work packages if it were
available: a little-endian toolchain and flags for the 64-bit PROM code; an
audit of every shared structure read as bytes (the flash config block, KLDIR
and KLCONFIG, the ARCS64 blocks, NVRAM and one-wire formats, compressed image
data); little-endian handling of 32-bit flash and memory reads (only 64-bit
Hub accesses are order-neutral); a 32-bit ARC layer next to the 64-bit one;
revalidation of the BaseIO PROM image. The shipped IP27 payload alone is
908,752 bytes with code from `0x1fc00000` to `0x1fc5afbf` (about 372 KB) plus
compressed images, and patching the binary for byte order is not feasible.
Size of the source work cannot be assessed from permitted material.

## 7. Single node, single CPU: what is lost

Acceptable and expected: node 0 only, processor A only, memory limited to what
a HAL can map (bank 0 in KSEG0, the rest by TLB). Lost: other nodes and
Routers (NT sees one node), processor B, graphics on Onyx2, the system
controller interface, hardware inventory, hot features, IOC3 Ethernet and PS/2
unless drivers are written, and the PROM after the switch (so no
return-to-monitor reboot except by a Hub reset into the original flash path).

## 8. Smallest experiments

| # | Question | Experiment (nothing edited here) | Settles |
|---|---|---|---|
| E1 | Can the QEMU CPU run little-endian in this machine, and does a cold reset change byte order cleanly? | Qtest: board with a mips64 binary, `big-endian` false and BE-clear reset-mode; a flash holding a tiny little-endian stub at the reset vector that reads a known RAM word and writes a marker; then a reset that switches from a big-endian run to a little-endian one, checking Config0, the marker and translation-block reuse | Section 5 CPU and reset claims |
| E2 | Does a 32-bit-kernel TLB entry with C = 2, UC = 1 reach the Hub and Bridge? | CPU ROM test in KX = 0: KSEG0/KSEG1 code, `dmtc0` EntryLo UC = 1 for `0x0100_0020` (`PI_CPU_NUM`) and `0x0800_0000` (Bridge ID), compare with the xkphys read; repeat with plain `mtc0` and record the UC the model derives | Section 2.2 |
| E3 | 32-bit reach of RAM and flash | Same ROM: read `ip27conf` at `0xbfc00068` and the PROM's SPB signature at `0x80001000` after the stock PROM has run | Section 2.2 |
| E4 | Bridge little-endian PIO and DMA | Bridge qtest after implementing A.2: non-palindromic 8-byte patterns through `SYS_END` = 0 with swap clear and set, 32- and 64-bit | Section 3 |
| E5 | Do 64-bit Hub register accesses and 32-bit lanes match the reading? | Little-endian ROM test: `ld`/`sd` on `PI_INT_PEND0`, `lw` at offsets 0 and 4 of a known register | Section 3 |
| E6 | Can the stock PROM load a big-endian shim that dumps its ARC state? | Existing netboot or disk path with a test ELF64 recording memory descriptors, the configuration tree and environment to RAM | Section 6 |
| E7 | Wired-entry handling by the NT kernel | Needs the sibling kernel study (`KeFillFixedEntry`-style paths) | Section 2.2 |

Hardware-only unknowns (no emulator run settles them; physical work needs the
owner's agreement first): what drives the R10000 mode bits on a node; whether
a Hub reset or a CPU enable release reloads them; whether the reset window can
be redirected from flash to RAM; Hub behaviour for narrow and non-coherent
accesses; Bridge rev 4 in little-endian system mode; whether a compatibility
address can reach a widget (the contested Linux observation).

## Exposure and sources

No restricted source was opened. Two unpublished documents state that parts of
them derive from vendor firmware source: the unpublished `origin2000-cpu-reset-mode` datasheet note
(its restricted entries S1, S3) and the library note `docs/library/early-mode-bit-check.md`.
Both came back from the Library as public with no exposure warning. They were
read before that was noticed; no claim here rests on them alone. The mode-word
check is re-derived from the PROM 6.156 payload. A reader who treats that as
exposure should say so before anyone implements the reset path from this note.
`refs/irix-source/`, the restricted software store, the NT research kernel and
leaked NT source were not touched. The only firmware read was the shipped
IP27 PROM payload through `<run-tool> disasm`, plus file sizes in the
firmware directory.

Main sources: R10000 User's Manual v2.0 (printed pp. 104, 153, 164-165, 239-240,
247, 256, 317); Bridge ASIC specification rev 4.0 (Table 11, Appendix A, pp. 87, 99);
IP27 PROM Technical Reference 108-0170-001 (pp. 2-3, 4-34); ARC specification 1.2;
QEMU manual pages `ip27.rst`, `hub.rst`, `bridge.rst`, `r10000.rst`, `baseio.rst`,
`prom-image.rst`; unpublished datasheet notes for the address map, Hub processor
interface, firmware structures and Bridge; public Linux `mach-ip27/spaces.h`,
`sgi-ip27/ip27-reset.c`, `mach-ip27/kernel-entry-init.h`, `arch/mips/Kconfig`.
