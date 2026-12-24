# Windows NT 4.0 for MIPS on the SGI Octane and Octane2: feasibility

Status: research note, unreviewed. Nothing was built, booted or tested for
it. It reads documents, public driver sources, public QEMU documentation, the
project's reverse-engineering repositories and the shipped 6.5.30 PROM image
(static reading only). What the NT kernel needs is the sibling study's subject
and is not repeated here; the O2 version of this question is in
[o2-feasibility.md](o2-feasibility.md).

Ratings: **established** (a published specification or a measurement on the
owner's Octane2 states it), **observed** (a capture, or a reading of a shipped
binary or of source at a named revision, shows it), **software expectation**
(a public driver or manual page assumes it), **inferred** (follows from the
cited facts, nobody states it), **unknown**.

## Verdict

**Not plausible as specified** (stock PROM boots, a big-endian shim switches
the CPU to little-endian, an ARC layer starts NT). Two facts decide it on the
CPU and memory side before any NT detail matters:

- The R10000 family takes its byte order from a mode word that an external
  agent (HEART on the Octane) drives at *cold* reset. A running program cannot
  change it, and nothing on the machine is known to let software change what
  HEART drives. A cold reset restarts the big-endian PROM, so the shim cannot
  make it little-endian.
- RAM sits at physical `0x20000000` and up. The only RAM reachable below
  512 MiB is a 16 KiB window at physical 0. A kernel that maps RAM through
  KSEG0 or KSEG1 has nothing to run on.

**Plausible with named conditions** only as a different design: a
little-endian firmware that replaces SGI's PROM, on hardware whose mode word
is changed, with an NT kernel and loader that do not assume RAM in KSEG0. Each
of the three conditions is unproven (sections 1, 2, 7). In the **emulator**
the design is reachable because QEMU's MIPS CPU already has runtime byte
order, but only as a labelled non-hardware variant; it cannot say anything
about the real HEART.

"Port SGI's own PROM" is not available to this project: the only source is
restricted, a binary cannot be converted by byte-swapping or patching, and
SGI code may not be committed (section 7).

## Hard blockers

| # | Blocker | Basis |
|---|---|---|
| B1 | Byte order is fixed at cold reset by the mode word HEART drives; soft reset keeps it; Config BE ignores software writes. No known HEART control changes it. | Section 1 |
| B2 | RAM starts at physical `0x20000000`; below 512 MiB only a 16 KiB window at 0 is RAM. NT/MIPS kernel and loader are built around KSEG0 RAM. | Section 2 |
| B3 | The PROM is big-endian code, loads only 64-bit ELF files of its own byte order, and cannot be called after a switch. A replacement firmware must bring up SDRAM, Crossbow, Bridge and graphics itself, and replacing it means rewriting the only boot flash. | Section 7 |
| B4 | NT has no IP30 HAL, no driver for IOC3, no miniport for the onboard ISP1040 that is known to exist for MIPS, and no driver for VPro or IMPACT. All are new code. | Sections 2, 4, 5 |
| B5 | Little-endian CPU behaviour of HEART and Crossbow is undocumented; only the Bridge specification covers a little-endian host. | Section 3 |

B4 and B5 are cost and risk, not impossibility. B1 to B3 are what make the
preferred boot chain unworkable.

## 1. Byte order at reset

| Question | Answer | Rating |
|---|---|---|
| Where the R10000/R12000 mode bits come from | The external agent on SysAD loads them during a cold reset: it drives the mode bits on SysAD, then asserts SysGnt\*. SysAD[24:0] land in Config[24:0]. | established: R10000 User's Manual v2.0 printed p. 162, 164 (sections 8.3, 8.5); NEC VR10000/VR12000 manual U10278EJ4V0UM PDF p. 180, 230 |
| Which agent on IP30 | HEART. Its processor interface unit "acts as the external agent for the R10000" and, "during reset, ... determines the number of processors and programs the PIU accordingly". | established: OCTANE Technical Report printed p. 2-16 to 2-17 |
| Where HEART gets the word | Not documented. No HEART register that holds the word, or an endian bit, is named in any source held: the MODE register's bits are all named by Linux `heart.h` (processor disables 63:60, request limits 59:51, trigger select 50:48, test and general-purpose flags 43:36, resets 28:22, enables below) and by the PROM monitor's decode table, and none selects byte order. | unknown (source of the word); established that no known MODE bit is endian (Linux `heart.h` at `db2ddb871435`; chips `devices/heart/README.md` at `b1e8192c5f1e`) |
| What HEART reports | STATUS bit 8 is named `HEART_STAT_BIG_ENDIAN`, beside bit 9 `R4K`, bit 10 `TRITON`, bit 11 `DIR_CNNCT`, bit 14 `HSTL_SDRV` and bits 7:4 processor-active. Read-only. The owner's Octane2 (HEART revision F) reads `0x8118`: bit 8 set. These bits look like board strap or configuration inputs, not software state. | name: software expectation (Linux `heart.h` line 236); value: established for that board (QEMU `heart.rst` section "Identity", `sgi-heart-octane2-piu`); "strap, not software state": inferred |
| Does HEART build the word per processor | The word carries a per-processor device number (bits 4:3) and clock dividers that differ between R10000 and R12000 parts, so HEART or the processor module composes it, not a fixed board constant. Whether a module-resident ROM, strap pins or HEART logic does so is unknown. | inferred from mode bits 4:3, 12:9, 21:19 (NEC p. 180-181) |
| Cold vs soft reset | Soft reset "without altering the mode bits"; CP0, CP1 and the caches are preserved. Only a cold reset reloads them. | established: R10000 UM v2.0 printed p. 163 (section 8.4) |
| Can software write BE | No. The PROM writes Config with the value 2 early in its start-up path, which sets K0 to uncached and would set BE to little-endian if bit 15 were writable; the PROM keeps running big-endian code afterwards. The QEMU page states a Config write changes only K0. | observed: PROM 4.17 at `0x1fc0072c` and `0x1fc30504`; QEMU `r10000.rst` section "Config and the reset mode word" (software expectation) |
| Status.RE | Reverses byte order in **user mode only**. Exceptions and the kernel run in kernel mode, so RE cannot make a little-endian kernel. | established: NEC manual PDF p. 222 (Table 11-10) |
| Soft reset or NMI entry | Reaches the PROM at the same reset vector; the PROM tells the cases apart by Status SR and NMI. | observed: PROM 4.17 `0x1fc003c0` |
| A HEART-initiated reset | MODE bit 23 `COLD_RST` and bit 22 `SW_RST`. Linux restarts an Octane by setting `COLD_RST`. The PROM sets `SW_RST` and polls MODE. Whether either reloads the mode word from the same source is not documented. | software expectation: Linux `ip30-power.c`; observed: chips README "Soft reset" (PROM `0xbfc30b6c`) |
| Second CPU start path | A secondary R10000 is held by a per-processor disable bit (MODE 63:60) and parks in the PROM waiting on an interrupt bit, then jumps through a pointer. Linux and OpenBSD launch it by writing a launch address into a per-processor record in low memory (physical `0x600 + 0x80*n`). The CPU is already running big-endian code in the PROM; the launch changes the target, not the byte order. | observed: PROM `0x1fc00880`-`0x1fc00918` (reads HEART PRID and STATUS bits 7:4, waits on interrupt-status bit 46+n, jumps through the word at physical `0x2000` when nonzero); software expectation: Linux `ip30-smp.c`, OpenBSD `ip30.h` |
| Does anything on the owner's Octane2 let a shim restart a CPU little-endian | Nothing known. Cold reset needs HEART to drive a different word; the only HEART control found for the CPU is the disable and reset bits, which restart it with whatever word HEART drives. | inferred (absence of any known register), not measured |

**Can the shim do it without reflashing?** No. Even a perfect cold reset
returns to the flash at the reset vector, runs the big-endian PROM, and
reloads the same mode word. Rating: established for the CPU side, inferred
for HEART.

**If the mode word must change on real hardware.** The strap, module ROM or
HEART input that selects byte order has to be found and changed. The IP30 and
processor-module schematics are not public. Where it sits is **unknown**.
The Octane2's R12000 module (`PM10360MHZ`, `030-1590-002` revision B) and the
Octane R10000 module (`PM10`, `030-0888-004`) are interchangeable on the same
IP30 board family, which favours the module or HEART carrying the word over
board resistors. Any change is a board modification on the owner's only
Octane2, with an unknown outcome for HEART and Crossbow in little-endian mode
(section 3), and with no stock PROM left to run (section 7). Risk: high;
reversibility: unknown.

## 2. Memory map

### 2.1 RAM and KSEG0

| Question | Answer | Rating |
|---|---|---|
| Where RAM starts | Physical `0x20000000`. OpenBSD `ip30.h`: "Physical memory on Octane starts at 512MB"; Linux `mach-ip30/spaces.h`: "Memory in IP30/Octane is offset 512MB". The owner's Octane2 reads bank descriptor 0 as `0x81470000`: valid, base 0, 256 MiB, which both public drivers place at `0x20000000`. | software expectation (OpenBSD `2df91d80c104`, Linux `db2ddb871435`); the descriptor read is established, its decode software expectation (QEMU `heart.rst` "Bank descriptors") |
| Why | The widget small windows (`0x10000000` to `0x1fffffff`) and the Bridge flash at `0x1fc00000` occupy the space under 512 MiB, so RAM was placed above them. | software expectation: OpenBSD `ip30.h` comment |
| Does KSEG0 or KSEG1 reach any RAM | No. KSEG0 and KSEG1 map physical `0` to `0x1fffffff`. The kernel text of every shipped IP30 OS lives at xkphys `0xa800000020000000` and above (IRIX `unix`, Linux `CAC_BASE`), i.e. physical `0x20000000` up, in 64-bit addressing. | observed: chips README (addresses such as `0xa800000020023f74` in `unix.IP30`); software expectation: Linux `spaces.h` defines `CAC_BASE` only for `CONFIG_64BIT` |
| Any RAM alias below 512 MiB | One: a 16 KiB window, physical `0x0000` to `0x3fff`. On the owner's Octane2: a word stored at `0x3000` reads back; a read at `0x3ffc` completes; a read at `0x4000` is a data bus error; an uncached read at `0x20003000` is a data bus error. It holds the exception vectors. | established for that board: `docs/research/ip30-owner-low-window-prom-capture-20261027.md` |
| Does the window share bytes with the RAM at `0x20000000` | Probably, with the first 16 KiB of SDRAM; the processor cannot read the high address to show it. | inferred (QEMU model choice, `ip30-machine.md` "HEART low memory"; two passages there cite findings from held IRIX source, which this note does not use) |
| Larger alias for big DIMMs | The owner's note suggests an alias at `0x40000000` or `0x80000000` with 512 MiB or 1 GiB DIMMs; untestable on 256 MiB. All above KSEG0 anyway. | unknown |
| Can HEART place RAM lower | Bank descriptors hold a base in units of 32 MiB, 9 bits, and both public drivers add `0x20000000`; whether that offset is fixed in HEART is not documented. | unknown |
| ARCS memory | The PROM reports up to 1 GiB (`0x20000000` to `0x5fffffff`) as ordinary memory and marks the rest reserved. | software expectation: OpenBSD `ip30.h` `IP30_MEMORY_ARCBIOS_LIMIT`, Linux `ip30-setup.c` |

**Consequence (B2).** A 32-bit NT kernel in KSEG0, an osloader that allocates
kernel pages below 512 MiB, and a memory manager that maps low pages
through KSEG0 find no RAM there. The kernel could not be loaded, let alone
run. The fix is not in the HAL: the loader and memory manager assumptions
change, or the kernel is linked into mapped space, or a non-hardware platform
gives it RAM at 0. What the NT loader and kernel actually assume is the
sibling study's question; this note records that the hardware gives them
nothing to assume.

### 2.2 What a 32-bit kernel can reach

Widget small window `w`: physical `0x10000000 + (w << 24)`, 16 MiB, inside
KSEG1 (`0xa0000000 | physical`), so no TLB entry or 64-bit access is needed.
Software expectation: OpenBSD `ip30_machdep.c` `ip30_widget_short`; QEMU
`ip30.rst` "Processor address map". Rows marked established were also read
through KSEG1 or the xkphys uncached window from the PROM monitor on the
owner's Octane2.

| Target | Physical | KSEG1 | Notes | Rating |
|---|---|---|---|---|
| HEART processor interface: mask, ISR, count, compare, mode | `0x0ff00000` | `0xaff00000` | 64-bit registers; counter at `+0x20000`, compare `+0x30000`, masks `+0x10000` | software expectation (Linux `heart.h`, OpenBSD `xheartreg.h`); established that descriptors read at `0xaff00020` on the Octane2 |
| HEART widget registers (widget 8) | `0x18000000` | `0xb8000000` | identification `0x6c00106d` on the Octane2 | established |
| Crossbow (widget 0) | `0x10000000` | `0xb0000000` | link status for each port; a widget probe reads each port's identification word at offset 4 | software expectation (OpenBSD `ip30_machdep.c`); the unpublished `xbow` datasheet note |
| Onboard Bridge registers (widget 15) | `0x1f000000` | `0xbf000000` | control, Device(n), interrupt, status; reads of status and Device registers answer on the Octane2 | established (QEMU `bridge.rst` measurements) |
| ISP1040 controllers (Bridge devices 0 and 1) | `0x1f200000`, `0x1f400000` | `0xbf200000`, `0xbf400000` | 2 MiB device windows; the PROM leaves Device(0) `0x100d1002`, Device(1) `0x100d1004`: PCI memory base `0x00200000`, `0x00400000`, direct-DMA byte swap set, coherent set | established for the Octane2 (QEMU `bridge.rst` "Device registers") |
| IOC3 (Bridge device 2) | `0x1f600000` | `0xbf600000` | 1 MiB window; Device(2) `0x10011005`, PCI base `0x00500000`; UART A at `+0x20178`, UART B at `+0x20170` (ns16550-compatible), so serial A is `0xbf620178` | window and base established; UART offsets observed (OpenBSD capture, `com0 at ioc0 base 0x00020178`) |
| IOC3 PS/2 keyboard and mouse, DS1687 clock and NVRAM, Ethernet | same window | | register maps in the unpublished `ioc3` datasheet note, the unpublished `ioc3-kbc-core` datasheet note; the clock sits behind IOC3's byte bus | software expectation |
| RAD1 audio (device 3) | `0x1f700000` | `0xbf700000` | not needed for boot | established (Device(3) `0x10011006`) |
| Graphics, widgets 9 to 12 | `0x10000000 + (w << 24)` | `0xb9000000` to `0xbc000000` | V12 at widget 11 on the Octane2 reads through `0xbb000004`; Octane IMPACT boards at 10 to 12 | established for widget 11 on the Octane2 (QEMU `odyssey.rst` "Measurements"); other widgets software expectation |
| Boot flash | `0x1fc00000` | `0xbfc00000` | Bridge widget 15 offset `0xc00000`, 2 MiB select, 1 MiB part repeating | established (QEMU `ip30.rst` flash wiring) |
| PCI memory outside device windows, and a PCI cage's devices | `2^35 + (w << 31) + 0x40000000 + pci` | none | needs more than 32 bits of physical address; the owner's Octane2 has no cage and no onboard function needs it | software expectation (QEMU `ip30.rst`) |

So **every onboard device NT needs for a first boot is reachable through
KSEG1 with plain 32-bit uncached accesses**, with no TLB entry. Anything
needing physical addresses above 4 GiB (the 2 GiB and 64 GiB widget windows, a
PCI cage) needs TLB entries with a PFN wider than 32 bits; whether the NT
MIPS page table entry can hold one is a kernel question for the sibling
study.

### 2.3 Access widths and 64-bit registers

HEART registers are 64 bits wide, and the bank descriptors answer correctly
only to 32-bit reads (Linux `heart.h` comments); the Bridge's registers are
32 bits wide in the data half of an 8-byte slot, reached on a big-endian
processor at slot plus 4 (QEMU `bridge.rst` "Register map"). The Odyssey and
ISP registers take aligned 32-bit accesses, the FIFO and configuration block
also 64-bit (QEMU `odyssey.rst`). A HAL therefore needs 64-bit `ld` and `sd`
for HEART, which the R10000 should execute in kernel mode with KX clear (NEC manual
PDF p. 222 describes KX as addressing only; the PROM itself uses 64-bit loads
through 32-bit compatibility addresses at `0x1fc00414`). Rating: inferred. Whether the NT trap and context code preserves the
upper register halves across an interrupt in a HAL that does this is a kernel
question, **unknown** here.

## 3. Device byte order from a little-endian CPU

| Question | Answer | Rating |
|---|---|---|
| Bridge | The specification covers a little-endian host: control bit 9 `SYS_END` ("System Endianess 1 = Big, 0 = Little", reset 1), Appendix A.1 big-endian and A.2 little-endian tables, each with and without byte swap, for 8, 16, 32 and 64-bit PCI targets (Tables 81 to 96). The no-swap little-endian tables put the byte at address *n* in the same byte position of SysAD and PCI (Tables 89, 90). | established: Bridge ASIC specification 4.0 printed p. 22 (Table 11) and p. 131-148; the "no swap is natural for a little-endian PCI device" reading is inferred from the OCR'd figures |
| Per-device swap | Device(n) bit 13 swaps programmed I/O, bit 19 direct DMA, bit 20 translated DMA; control bits 22 and 23 swap the `0x40000000` and I/O ranges. The PROM leaves bit 13 clear on every slot and bit 19 set on the two SCSI slots. | established (Bridge spec Table 36; QEMU `bridge.rst` measurements) |
| What a little-endian CPU needs from them | For little-endian PCI devices (IOC3, ISP1040): clear `SYS_END`, program PIO swap clear, DMA swap clear, and drop the "slot plus 4" convention: a 32-bit register is at the slot address itself. The PROM's swap-set slots (bit 19) would need clearing. | inferred |
| HEART and Crossbow | HEART's STATUS reports big-endian and HEART turns SysAD bytes into XIO byte enables; whether it does so for little-endian is not documented. The Crossbow datasheet names no byte-order field. A little-endian processor reaching a 64-bit XIO register needs HEART to put the 32-bit halves where the widget expects them. | unknown (HEART); inferred that Crossbow is byte-order neutral (it forwards packets) |
| IOC3 and ISP1040 registers | PCI devices: little-endian registers. The big-endian IRIX and OpenBSD drivers compensate with `address XOR (4 - width)` in software and descriptor swaps, or with Device(n) swap bits. A little-endian host reaches them unswapped. | software expectation (OpenBSD `com_ioc.c`/Linux `mangle-port.h` as summarised in QEMU `bridge.rst`; `isp1040.md` line 239) |
| Odyssey and IMPACT | The Odyssey aperture is documented as big-endian from the host. A little-endian host sends command words that must be word-swapped, or the board needs a swap control that is not known. | software expectation (QEMU `odyssey.rst`); swap behaviour unknown |
| DMA byte order | A little-endian host needs no DMA swap for IOC3 and ISP1040. Bridge direct DMA maps PCI `0x80000000 + physical` to widget 8 unchanged (the PROM leaves direct-map register `0x00800000`); a 32-bit bus master therefore reaches physical `0` to `0x7fffffff`, which is 1.5 GiB of RAM. | observed (register value); software expectation (OpenBSD `xbridge.c` `dma_constraint` 31-bit; QEMU `heart.rst` "PCI DMA through Crossbow") |

The Bridge's byte-swapping features do help: the specification supports a
little-endian host on the PCI side. They do not help HEART, the Crossbow or
the graphics widgets, which sit between the CPU and the Bridge or beside it.

## 4. Interrupts, timers, DMA, cache and the second processor

- **Interrupts.** HEART has 64 vectors in five levels reaching CPU IP2 to IP6:
  level 0 to IP2, level 1 (vectors 16 to 31) to IP3, level 2 (32 to 49,
  including inter-processor interrupts 46 to 49) to IP4, the HEART timer
  (vector 50) to IP5, errors (51 to 63) to IP6. Software expectation: Linux
  `heart.h`, QEMU `ip30.rst`. IOC3 serial and keyboard enter at Bridge input
  4, HEART vector 16; IOC3 Ethernet at input 2. The OpenBSD capture shows the
  two SCSI controllers at `irq 8` and `irq 9`. The Bridge forwards interrupts
  as XIO packets whose destination vector the OS writes; the PROM leaves
  values that firmware, not wiring, sets. An NT HAL needs a HEART ISR and mask
  dispatcher behind each of those IPx lines; the IRQL mapping is the HAL's
  design. Rating: software expectation.
- **Timers.** CP0 Count and Compare run at half the pipeline clock (97.5 MHz
  on a 195 MHz Octane, 180 MHz on the 360 MHz Octane2); OpenBSD's capture
  shows its clock on CPU interrupt 5 through Count. HEART has a 52-bit
  counter at 12.5 MHz (80 ns) and a 24-bit compare, interrupt vector 50.
  Rating: established for CP0 (R10000 UM section 14.8 as cited by QEMU
  `ip30.rst`); software expectation for HEART (Linux `heart.h`; `ip30-setup.c`
  calibrates CP0 against HEART). The PROM's NMI entry busy-waits on the
  HEART counter (`0x1fc00424`).
- **DMA coherence.** HEART's PIU watches the type and location of I/O-to-memory
  operations "to maintain data coherency" between the caches and memory
  (OCTANE Technical Report printed p. 2-17, established). Whether it is on
  from reset or by a MODE bit (`IO_COH_EN`, bit 14 in Linux's naming) is
  unknown; the PROM leaves Device(n) bit 16 (coherent) set on the fitted slots
  (observed on the Octane2). An NT HAL can use cached DMA buffers only after
  that is settled; without it, uncached DMA buffers through KSEG1 work.
- **Cache.** 32 KiB primary I and D, 1 MiB (Octane R10000) or 2 MiB (Octane2
  R12000) secondary, external, physically indexed. Kseg0 cache algorithm
  comes from mode bits 2:0 and the PROM writes K0=2 (uncached) at start. Index and hit cache operations differ from the R4000 NT
  was written for; the sibling study covers kernel cache assumptions, and the
  NEC manual's note that LLAddr is "a read/write scratch register used for NT
  compatibility" (PDF p. 231, established) shows NT was a design target of the
  R10000.
- **Second processor.** HEART supports up to four, the Octane two. All
  processors share HEART's one byte-order bit, so a second CPU is little-endian
  or not together with the first. The start path is in section 1. A first
  target is single-processor; the owner's Octane2 has one CPU.

## 5. Display at boot

| Question | Answer | Rating |
|---|---|---|
| What the PROM does | With `console=g` (default on a fresh NVRAM) it draws its menus on the graphics board; with `console=d` or no board it uses IOC3 serial port 1. The image contains the V12 bring-up code (strings `odsy_reconfigDCD2FPLD`, `odsy: frame buffer/fullscreen accum config ...`). | observed: PROM 4.17 image strings; QEMU `ip30.rst` launch notes |
| Octane2 VPro (Odyssey, V12 at widget 11) | A 0x410000-byte aperture at widget offset 0, big-endian from the host, with a command FIFO at `+0x110000`, a data FIFO at `+0x400000` and status at `+0x1064`. Text is drawn with OpenGL command words (vertex, color, begin/end quads); there is no linear frame buffer in the aperture. OpenBSD's `odyssey.c` is a working wscons console driver for it, written from Skowronek's reverse engineering, and relies on firmware having brought the board up. | aperture: software expectation (OpenBSD `odysseyreg.h`; QEMU `odyssey.rst` "Register map", where framebuffer base and tiling are *unknown*); driver reliance: software expectation |
| What the board needs before drawing | IRIX loads a 12288-word microcode image and sets routing and interrupt registers at init (`odsyInitCfifo`); the PROM's copy of the routing writes is recorded. Whether the PROM-initialised state is enough for a foreign driver to draw is not shown by a run of ours. | observed (odsy repository `origin/main` `94819e5d1e75`, `devices/board/interrupts-fifo-reset.md`, `COVERAGE.md` "Reset"); sufficiency unknown |
| IMPACT (MGRAS, Octane) | Command packets of 64 bits (`0x0018000400000000 | reg << 40 | value`) written to the main port; OpenBSD `impact(4)` draws text with the same framing and no context switch. The PROM paints its console with FILLMODE block fills and glyph rows; modelled from one traced PROM boot, never captured from a board. | software expectation (OpenBSD); inferred (PROM sequence), the unpublished `mgras-raster-display` datasheet note "IP30 PROM graphical console" |
| What boot text needs | The ARC console path: osloader writes to ConsoleOut; a HAL writes its own text for bug checks. Either goes to the IOC3 UART (ns16550-compatible, simple) or to a glyph renderer through the FIFOs above. Serial is the realistic first target; graphics text is a driver written from the RE repositories and OpenBSD, with an unknown byte-order step for a little-endian host. A graphical NT desktop is out of reach: neither board exposes a linear frame buffer a generic driver can use, and the owner's Octane2 has no PCI cage for another card. | inferred |
| Our RE repositories | Odyssey: odsy repository `origin/main` `94819e5d1e75` (BUZZ command words, display FIFO at `+0x400000`, cursor and overlay formats, PROM routing writes). MGRAS and IMPACT: the unpublished datasheet notes named above and `mgras-openbsd-raster.md`. HEART, Bridge, Crossbow and flash facts: chips repository `origin/main` `b1e8192c5f1e`. | observed |

## 6. Emulator side

QEMU `sgi-origami` at `31bd5b20a136`.

| Item | State today | Needed for a little-endian guest |
|---|---|---|
| CPU byte order | Runtime: translation takes the memory-operation order from Config0 bit 15 (`mo_endian`, `disas_is_bigendian`); the CPU property `big-endian` defaults to the build's order. `octane.c` forces it true (line 730). The R10000-family code refuses a reset-mode word whose BE bit disagrees with the property. | A machine option clearing the property and the reset-mode BE bit. observed |
| Build | `SGI_OCTANE` and the other SGI machines `depends on MIPS64 && TARGET_BIG_ENDIAN` (`hw/mips/Kconfig`), so they are absent from `mips64el-softmmu`. MTTCG is advertised only for big-endian 64-bit targets. | Either lift the Kconfig dependency for a mips64el build, or run a little-endian CPU in the big-endian binary through the runtime property. A mips64el build would also lose MTTCG. observed |
| HEART | Registers declared big-endian, 64-bit, 32-bit accesses at the high-half address; STATUS bit 8 constant. | STATUS bit 8 clear; a defined meaning for a 32-bit access at the low-half address. Semantics are a **model choice**, not hardware: nothing documents how HEART places bytes for a little-endian processor. |
| Bridge | `SYS_END` stored, ignored ("the model always places bytes for a big-endian system"); placement tables are the big-endian rows. | Implement Appendix A.2 for PIO, direct and translated DMA, and the control-bit-9 effect. Established tables; real-chip behaviour unmeasured. |
| IOC3, ISP1040, RAD1 | Declare their own register byte order; the memory API swaps for a little-endian CPU automatically. DMA descriptors and mailbox byte order follow the Bridge swap settings. | Re-run the contract qtests with a little-endian CPU and no swap bits. |
| RAM | 16 KiB window at 0 aliasing SDRAM's first 16 KiB; `0x20000000`-`0x20003fff` bus-errors; RAM from `0x20004000`. | None for a faithful model. A guest that needs RAM at 0 needs a labelled non-hardware option. |
| Reset | Cold reset reinstalls the configured mode word. No guest-visible way to change it. | A hidden experiment flag that makes a HEART `COLD_RST` reload a little-endian word, so a big-endian PROM can hand off to a little-endian shim. **Invents hardware behaviour**; it must stay off by default, be labelled non-hardware, and never be cited as evidence about the board. |
| Firmware | `-bios` only a stock IP30 PROM; `-kernel` refused. | A little-endian test firmware, or a non-stock payload path for the experiment. |
| NT-relevant CPU | R10000 and R12000 identity words, caches, TLB, CP0. LLAddr scratch semantics (NEC p. 231) not checked in the model. | Check LLAddr, uncached-accelerated, and cache operations against NT's use once the sibling study lists them. |

The emulator can prove that a little-endian kernel can drive the model's
HEART, Bridge, IOC3 and ISP1040 and that the 16 KiB / `0x20000000` layout
breaks a KSEG0 kernel. It cannot prove anything about the real HEART's
little-endian behaviour, which is exactly what the unknowns in sections 1 and 3
turn on.

## 7. The PROM

Image: PROM Monitor SGI Version 6.5 Rev 4.17 IP30, Jan 20, 2004, 879,312
bytes, SHA-256 `ee4722ca6f9b821ffadf156346c4d69bf5be71fc4b911cee75e36a1f51a49972`
(`assets/prom-catalog.toml`). Static disassembly (`<run-tool> disasm`
listing): 206,038 decoded instructions, 3,190 functions, 13,790 words that
are data. No Ghidra project was built; the listing and an `strings` pass are
the basis, and nothing here quotes decompiled output.

### What the PROM does that a shim would depend on

| Step | Detail | Rating |
|---|---|---|
| Reset vector | `0x1fc00000` is a table of jumps; cold, soft-reset and NMI entry are separated by Status SR and NMI bits; instruction words are big-endian encodings (the first word is a big-endian `j`). | observed: PROM `0x1fc00000`-`0x1fc003e0` |
| Processor roles | Reads HEART PRID and STATUS bits 7:4; a non-boot processor waits on an interrupt bit and jumps through the word at physical `0x2000`; strings `launch_slave: error`, `Clearing CPU disable mask with diagmode NMI hook`. | observed |
| Memory | Programs HEART: eight SDRAM mode writes `(n << 16) | 0x21`, refresh `0x84000`, mode bits 4, 11, 17, then probes and writes the bank descriptors and builds ARCS descriptors. HEART's density decoding and the response to its probe are not known. | observed (chips README, PROM `0xbfc0099c`-`0xbfc009d8`); unknown (decode) |
| Bus and widgets | Brings up Crossbow links and the onboard Bridge, programs Device(n) windows and swaps, direct map `0x00800000`, interrupt routing; reads one-wire board records. | observed (QEMU `bridge.rst` measurements); partial |
| Devices | SCSI (`qlconfigure`, 16 targets on the second controller), IOC3 serial, DS1687 clock, graphics (`odsy_*`), BOOTP and TFTP for network boot. | observed (strings) |
| ARCS interface | Environment variables `SystemPartition`, `OSLoader`, `OSLoadPartition`, `OSLoadFilename`, `OSLoadOptions`, `AutoLoad`, `ConsoleIn`, `ConsoleOut`. SGI's component-type enumeration differs from Microsoft's ARC specification (OpenBSD's header selects `__sgi__` or `__arc__` orderings), and the variable names are mixed case; the ARC specification's are believed to be upper case, which this study did not check. | observed (strings); software expectation (OpenBSD `arcbios.h`); the NT loader's exact expectations are the sibling study's |
| Loader | "Can't boot 32 bit ELF"; "WARNING: file loaded but not executed: opposite endian". The PROM starts only 64-bit ELF files of its own byte order. | observed: strings near file offset `0x97127` (loader error messages); behaviour inferred from the strings |

### What the shim needs from it, and what survives

A big-endian ELF64 shim loaded by the PROM from the volume header, a
filesystem or the network keeps working: it runs under the PROM's ARCS
callbacks, which are big-endian code in memory the shim can still read. After
a (hypothetical) switch to little-endian none of that is callable, so the
shim becomes a complete firmware: it must carry its own disk driver (SCSI
through the ISP1040), console (IOC3 UART or the board FIFOs), timer, memory
map and a little-endian ARC vector table and configuration tree with the
names and orderings NT's loader expects. The PROM leaves useful state behind:
SDRAM initialised, Bridge windows and swaps set, widgets alive, graphics
initialised, secondary processors parked. A shim could reuse that state if
the endian switch were not the problem.

### Porting SGI's PROM to little-endian ARC

- **Source.** Not available. The only source is IRIX source, which the
  project's rules exclude, and SGI code may not be committed. "Port" would
  mean new code from public documents, our RE repositories and observed PROM
  behaviour.
- **Mechanical conversion of the binary.** Not possible. Instruction words
  can be byte-swapped, but `lwl`, `lwr`, `ldl`, `ldr`, `swl`, `swr` change
  meaning with byte order; every sub-word access, packed structure, string
  constant, ELF header it parses, ARCS structure and `address XOR` device
  access assumes big-endian; HEART and Bridge 32-bit registers are at
  slot plus 4; the flash image is read as big-endian words through a 16-bit
  path. Inferred from the instruction set and the device contracts above.
- **Scale of a new little-endian ARC firmware.** HEART memory bring-up and
  ECC initialisation (partly documented in chips, density decoding unknown),
  Crossbow link and widget probing (specification held), Bridge (specification
  held), IOC3 (public drivers), ISP1040 (public driver), DS1687, graphics
  initialisation including the V12 microcode load (odsy repository) or IMPACT
  command setup, secondary-CPU parking, and the ARC tree, environment and
  memory descriptors. The pieces are known individually; the memory
  controller's hardware initialisation is the part where an error is a dead
  machine. 
- **Flashing.** One boot flash select holds a part; the alternate select
  returns all ones on the Octane2 (established, QEMU `ip30.rst`), so there is
  no second image to fall back on, and the strap choosing the select is
  hardware. Writing needs the Bridge flash write enable (control bit 31,
  specification 3.2.5) and an unidentified part's command set (the part is not
  identified in any source held). A bad image leaves the only Octane2 without
  a boot path and needs an external programmer. Risk: high.

## Smallest experiments

Emulator first. Any hardware step below is a proposal only and must be a read
of a named register after PROM start-up, under the project's hardware-test
rules; none is requested now.

| Blocker | Smallest experiment | Settles |
|---|---|---|
| B1 byte order, emulator | Add a machine option that starts the R12000 little-endian with a four-instruction little-endian ELF in the flash slot that stores a word to Bridge control (`SYS_END` clear), reads HEART STATUS, and writes IOC3 UART A. Record what each access returns. | Only that the model's devices can be driven little-endian; says nothing about silicon. |
| B1 byte order, hardware | None that is read-only. The source of the mode word cannot be read from registers: the PROM monitor shows HEART STATUS (`0x8118` already held) and not the word HEART drove. What would settle it is SGI documentation of HEART's reset inputs, or a board inspection and schematic for the processor module and IP30 boards. | Source of the word: unknown, stays unknown without that. |
| B1, hand-off chain | Behind a labelled non-hardware flag, make `COLD_RST` reload a little-endian word and run the stock PROM to a big-endian shim that triggers it, into a little-endian stub. | That the *software* hand-off logic is sound; not that hardware can do it. |
| B2 memory | Boot a little-endian test kernel linked at KSEG0 on the unmodified model: it must fail at the first RAM access above the 16 KiB window. Then repeat on a labelled variant with 256 MiB aliased at 0 to see what else in NT breaks, independent of the hardware answer. | That B2 is real in the model (already established on the owner's Octane2), and the next NT-side failure after it. |
| B3 PROM | Run the stock PROM, load a big-endian ELF64 shim, then a little-endian ELF64 and confirm the "opposite endian" refusal on the model. | The string-level inference about the loader. |
| B3 firmware | Write the smallest little-endian firmware that initialises the modelled HEART memory descriptors and prints through IOC3 UART A. | Cost of the firmware path in the emulator; hardware fidelity of the init sequence stays unmeasured. |
| B5 HEART and Crossbow little-endian | None possible in the emulator (it would be written from our own choice). Hardware only after a mode-word change. | Stays unknown. |
| DMA coherence and `IO_COH_EN` | Hardware proposal, read-only: read HEART MODE (`0x0ff00000`) at the PROM monitor on the owner's Octane2 and compare bit 14 with the state a coherence test would need. Side effects of a MODE read are not documented; not requested. | Whether I/O coherence is on after the PROM. |

## Unknowns that remain

1. Which hardware input supplies the R10000/R12000 mode word on the Octane
   and Octane2, and whether HEART exposes any control over it. No public
   source says.
2. HEART's behaviour for a little-endian processor: byte position mapping,
   byte enables, the 32-bit halves of 64-bit registers. The same for
   Crossbow forwarding and the graphics widgets.
3. Whether HEART's bank base offset `0x20000000` is fixed, and whether a
   larger DIMM adds aliases at `0x40000000` or `0x80000000`.
4. Whether the low 16 KiB window shares bytes with SDRAM at `0x20000000`, and
   what a bus master sees there.
5. The boot flash part number and command set; the Octane2 strap value is
   known (status word `0x62`), the part is not.
6. Whether NT's MIPS page table entry, trap frame and loader can use RAM
   above KSEG0 and physical addresses above 4 GiB, and whether an R10000 HAL
   exists in a form we could use (the NEC manual's NT note establishes intent
   only; this study did not verify a shipped HAL). Sibling study.
7. Whether a PROM-initialised VPro or IMPACT board is enough for a foreign
   driver to draw text, and the host byte-order step for a little-endian CPU.
8. HEART `IO_COH_EN` state after the PROM.
9. NT driver availability: ISP1040 miniport for MIPS, IOC3 serial, keyboard,
   mouse and RTC drivers (all new in any case).

## Sources

run-tool worktree base `fc14e9c57f66`; documents are under `docs/`.

- QEMU `sgi-origami` `31bd5b20a136c5c7ae13ee85a7e6ce6ef7eafd7d`:
  `docs/system/mips/sgi/ip30.rst`, `hardware/heart.rst`, `hardware/bridge.rst`,
  `hardware/odyssey.rst`, `hardware/r10000.rst`; `hw/mips/sgi/octane.c`,
  `hw/mips/Kconfig`, `target/mips/` (runtime byte order).
- unpublished datasheet notes: `ip30-heart.md`, `ip30-machine.md`,
  `ip30-octane2-machine.md`, `ip30-r10000.md`, `ip30-r12000.md`, `bridge.md`,
  `xbow.md`, `ioc3.md`, `mgras-raster-display.md`; research note
  `research/ip30-owner-low-window-prom-capture-20261027.md`. Two datasheet
  passages (`ip30-heart.md` start-up and processor paragraphs,
  `ip30-machine.md` "HEART low memory") quote findings from held IRIX source.
  They were read; nothing above relies on them except the *inferred* sharing
  of the low window with SDRAM.
- Library: MIPS R10000 Microprocessor User's Manual v2.0 (printed p. 162-164);
  NEC VR10000/VR12000 User's Manual U10278EJ4V0UM (PDF p. 180-182, 222-231);
  SGI OCTANE Technical Report (printed p. 2-3, 2-15 to 2-17); SGI Bridge ASIC
  specification 4.0 (printed p. 22, 131-148).
- Public sources: OpenBSD/sgi `2df91d80c104636deeef8124252ddd5951b55fbf`
  (`ip30.h`, `ip30_machdep.c`, `xbow/odyssey.c`, `odysseyreg.h`,
  `mips64/arcbios.h`); Linux `db2ddb87143519e20a95aa36c60b36107b736a58`
  (`arch/mips/include/asm/sgi/heart.h`, `mach-ip30/spaces.h`,
  `arch/mips/sgi-ip30/ip30-setup.c`, `ip30-smp.c`, `ip30-power.c`); Miod
  Vallat's OpenBSD/sgi story part 4 capture (Octane boot, widget 9 ImpactSR,
  Bridge at widget 15).
- RE repositories: chips `origin/main` `b1e8192c5f1ee6b32e7ffa208626397338af7c1a`
  (`devices/heart/README.md`, `platforms/ip30/flash.md`); odsy `origin/main`
  `94819e5d1e75295915a4c2261954339c7462bf83`.
- Shipped firmware: IP30 PROM 4.17 (hash above), read through the shared
  disassembly listing and `strings`; disassembly addresses are the image's own
  (`0x1fc00000` base). Not opened: `refs/irix-source/`, `assets/` outside the
  PROM image, the restricted software store, the Windows Research Kernel,
  NT source, and the research notes that reason from vendor source.
