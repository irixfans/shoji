# Windows NT 4.0 for MIPS on the SGI O2: feasibility

Status: research note, unreviewed. Nothing was built, booted or tested for
it. It reads documents, public driver sources, public QEMU documentation and
the shipped 6.5.30 PROM image (static reading only). What the NT kernel
needs is the sibling study's subject and is not repeated here.

Ratings: **established** (a published specification states it), **observed**
(a capture, photograph or reading of a shipped binary shows it),
**software expectation** (a public driver or manual page assumes it),
**inferred** (follows from the cited facts, nobody states it), **unknown**.

## Verdict

**Not plausible as specified** (stock PROM boots, a big-endian shim switches
the CPU to little-endian, an ARC layer starts NT). The byte order is fixed by
a reset-time strap that no software on the machine can change, and a
big-endian PROM cannot be called once the CPU is little-endian.

**Plausible with named conditions** only as a different design:

- *Emulator:* a little-endian O2 variant booting a little-endian ARC
  firmware directly, with no stock PROM. QEMU's CPU already has runtime byte
  order. The cost is the machine model and the firmware, not the CPU core.
- *Real R5000 O2:* only with a hardware change to the CPU module's boot-mode
  serial PROM (or strap) plus a replacement little-endian flash image. Whether
  CRIME, MACE and GBE then behave correctly with a little-endian CPU is
  **unknown**, and the one source that speaks to it lists little-endian
  support as something to remove.

"Port SGI's own PROM" is not available to this project: the only source is
restricted, and a binary cannot be byte-order-converted by patching (section 7).

## Hard blockers

| # | Blocker | Basis |
|---|---|---|
| B1 | Byte order is set from the boot-mode serial stream and pin at cold reset; software cannot change it. | Section 1 |
| B2 | The PROM is big-endian code; after a switch nothing in it is callable, so the "shim" must carry its own disk, console and timer drivers. It is a firmware. | Section 7 |
| B3 | Little-endian CPU behaviour of CRIME, MACE and GBE for sub-doubleword accesses is undocumented; MACE and GBE are big-endian only. | Sections 1, 3 |
| B4 | A port of SGI's PROM needs restricted source; a binary patch cannot do it. A clean-room little-endian ARC firmware is new code. | Section 7 |
| B5 | GBE scans out tiled, big-endian-ordered memory; NT has no GBE display driver and no linear frame buffer exists. | Section 5 |
| B6 | KSEG0 reaches only the first 256 MiB of RAM; devices start at 256 MiB. | Section 2 |
| B7 | QEMU admits only R10000/R12000, only 1 GiB, and forces big-endian. The R5000 O2 is held on unknown mode inputs. | Section 6 |

## 1. Byte order at reset

| Question | Answer | Rating |
|---|---|---|
| Who supplies boot-mode bits on R10000/R12000 O2s | A serial ROM on the CPU board, read by CRIME through its MODE_CLK and MODE_DIN pins during power-on and cold reset; 64 bits, which CRIME delivers to the CPU over SysAD. | established: CRIME 1.5 spec PDF p. 216-218 (Fig. 8-1) and p. 226 (decision: two extra connector pins, serial ROM on the CPU board) |
| Endian bit | R10000 mode bit 15 ("MemEnd"), default 1 big-endian. Copied into Config0 at cold reset. | established: CRIME spec PDF p. 219 (Table 8-1); R10000 manual printed p. 164-165 as recorded in `docs/datasheets/o2-r10000-module.md` |
| Who supplies them on R5000 | Not documented for the O2. The CRIME spec says R4x00/R5K systems use dedicated mode pins on the CPU rather than CRIME's serial port. The R5000 reads a 256-bit stream through ModeIn at VccOk; stream bit 8 (EndBit) is ORed with a BigEndian input pin. | R5000 mechanism: established (NEC VR5000 UM printed p. 214-220, Table 10-1). O2 wiring: unknown. CRIME wording: established (spec PDF p. 226, "dedicated pins as in the R4x000 and R5K"). |
| A mode PROM exists on R5000-class O2 modules | A hobbyist report on the RM5271 module (PCB 034-1451-004) describes a Xilinx serial PROM, eight-lead surface-mount, sending 32 boot-mode bits; clock-multiplier bits 5-7 match the NEC bit positions. The author desoldered it and fitted a reprogrammed one for an RM7000C swap. | observed for RM5271 modules. For the owner's R5000 module: inferred. Retained at `docs/library/cache/o2/sgidepot-rm7000c-cpu-upgrade-report.html`, SHA-256 `ccb340b9...151f`. |
| Can software change it | No. NEC: "Software cannot change the endianness of the System interface"; Config.BE is read-only. | established: NEC VR5000 UM sec. 15.11, printed p. 267; Config table p. 131 |
| Status.RE | Reverses byte order in **user mode only**. Kernel and supervisor mode keep the reset-time order, and exceptions run in kernel mode. A little-endian kernel cannot be built from RE. | established: NEC VR5000 UM printed p. 143. The CRIME spec states nothing for or against. |
| Soft or warm reset | R5000 warm reset (Reset*) keeps internal state and does not re-read the stream. CRIME 1.1 offered a warm reset for the R5K; CRIME 1.5 does not support one for R10K/R12K. | established: NEC UM p. 214-215; CRIME spec PDF p. 215-216 |
| Cold reset from software | CRIME control register bit 11 ("Cold Reset", read/write, hardware clears it) restarts the system with a power-on reset. The R10K sequence re-reads the serial ROM, so the same word returns. Linux restarts an O2 by writing this bit. | established: CRIME spec PDF p. 114-115; software expectation: Linux `ip32-reset.c`, `crime.h` (linux-mips `c9bace5bce3e`) |
| Cold reset also restarts the PROM | The CPU leaves reset at the flash. | established: CRIME spec PDF p. 48 (ROM window), R5000 reset vector NEC UM p. 161-163 |
| CRIME's own idea of byte order | Control register bit 8, read-only, reset "NA": 0 little-endian, 1 big-endian. Pin table: a Big_Endian input says "CRIME/CPU protocol is little endian" when 0; the note says 1.5 takes it from the mode stream and the pin "could be eliminated". The revision-history list still contains "Remove Support for Little Endian" as an open item. | established that the bit and pin exist (spec PDF p. 115 and p. 29); the intent to remove little-endian support: established as a written to-do (p. 234), outcome unknown. |

**Can the shim do it without reflashing anything?** No. The shim runs in kernel
mode and can write the CRIME cold-reset bit, but the reset re-reads the
strap, which is unchanged. Nothing writable holds the byte order. Rating:
established for R10000-family (serial ROM read-only from software), inferred
for the owner's R5000 module (mechanism established, wiring unknown).

**What would have to change on real hardware.**

1. The module's mode stream or the BigEndian pin must select little-endian.
   If the pin is hard-wired high, the stream cannot override it (EndBit is
   ORed with it): **unknown**.
2. The system must tolerate a little-endian CRIME protocol (pin or stream).
   CRIME's description of little-endian SysAD lanes is the only evidence; any
   board strap that feeds CRIME's pin is **unknown**.
3. The flash must hold little-endian code (section 7). The flash part (AT29C040A)
   sits in a socket on the two photographed system boards, so replacement needs no
   soldering (observed: `docs/datasheets/o2-prom-rom.md`, retained photographs).

Risk: the module change is surface-mount rework on a 1990s CPU board, with the
original PROM retained as the way back. Wrong mode data can leave the module
unable to start, and a little-endian module will not boot the stock
big-endian flash, so a failed attempt leaves the machine dead until the
module or the PROM is restored. I rate this a hardware-modification project,
not a software experiment.

## 2. Memory map

CPU physical map, all rows established from CRIME 1.5 spec PDF p. 47-52
(Table 3-1) except where noted. R5000 has a 36-bit physical space; NT's 32-bit
kernel reaches only the first 512 MiB through KSEG0/KSEG1.

| Physical | Size | What | KSEG1 address | Reachable by a 32-bit HAL |
|---|---|---|---|---|
| `0x00000000` | 256 MiB | Low RAM alias (aliased into KSEG0 by design) | n/a (RAM) | yes, via KSEG0 `0x80000000` |
| `0x10000000` | 32 MiB | Linear frame buffer window (CRIME renderer) | `0xB0000000` | yes |
| `0x12000000` | 32 MiB | Depth buffer window | `0xB2000000` | yes |
| `0x14000000` | 32 MiB | CRIME registers (`0x14000000` CPU interface, `0x14000200` memory control, `0x15000000` renderer) | `0xB4000000` | yes |
| `0x16000000` | 16 MiB | GBE registers | `0xB6000000` | yes |
| `0x17000000` | 16 MiB | VICE (not fitted in the model) | `0xB7000000` | yes |
| `0x18000000` | 32 MiB | PCI low I/O | `0xB8000000` | yes |
| `0x1a000000` | 32 MiB | PCI low memory | `0xBA000000` | yes |
| `0x1c000000` | 4 MiB | PCI configuration window (Linux uses the config address/data registers instead) | `0xBC000000` | yes |
| `0x1f000000` | 4 MiB | MACE registers | `0xBF000000` | yes |
| `0x1fc00000` | 4 MiB | Boot flash | `0xBFC00000` | yes |
| `0x20000000` | 512 MiB | High RAM alias (responder shown as "?") | n/a | TLB only |
| `0x40000000` | 1 GiB | Full RAM | n/a | TLB only |
| `0x80000000` | 1 GiB | RAM without ECC checking | n/a | TLB only |
| `0x1_0000_0000`, `0x2_0000_0000` | 4 GiB each | Full PCI I/O and memory | n/a | TLB with a 36-bit PTE |

The CRIME text says the first 256 MiB of RAM are aliased into KSEG0 so
operating-system structures need no TLB entries, the first 32 MiB of PCI I/O
and memory are aliased into KSEG1, and a location must be reached through
only one of the low, high and full aliases or caches go incoherent (PDF p. 47,
established). The consequence for NT is **inferred**: KSEG0 holds at most
256 MiB of RAM; above that the kernel must map memory through the TLB. Whether
NT's memory manager tolerates a physical map with RAM in `0-256 MiB`
and device windows from `256 MiB` upward is the sibling study's question.
Page-table entries wide enough for `0x2_xxxxxxxx` PCI space are **unknown**
(32-bit NT PTE width not checked here).

MACE sub-blocks (offsets from `0x1f000000`; established, MACE 2.0 spec p. 181,
and observed in the OpenBSD and NetBSD boot captures cited by QEMU's
`ip32.rst`/`mace.rst`):

| Offset | Block | Access |
|---|---|---|
| `0x080000` | PCI host bridge; `0x080cf8` CONFIG_ADDRESS, `0x080cfc` CONFIG_DATA | 32-bit |
| `0x280000` | Ethernet MAC (not on PCI) | 64-bit |
| `0x300000` | Audio interface (AD1843 codec behind it) | 64-bit |
| `0x310000` | Peripheral control, interrupt status/mask, serial DMA | 64-bit |
| `0x320000` | PS/2 keyboard and mouse | 64-bit |
| `0x330000` | I2C | 64-bit |
| `0x340000` | UST counter and compare timers | 64-bit |
| `0x380000` | Parallel port | mixed |
| `0x390000`, `0x398000` | Serial ports 1 and 2 (16550-class) | byte, registers 256 bytes apart (Linux `ip32-platform.c`) |
| `0x3a0000` | DS1685/DS1687 RTC and NVRAM | byte, registers 256 bytes apart |

Other devices NT needs:

| Device | Where | Rating |
|---|---|---|
| Two AIC-7880 SCSI controllers | PCI devices 1 and 2 behind MACE; interrupts CRIME bits 8 and 9 | observed (captures), software expectation (Linux `irq_tab_mace`), QEMU `mace.rst` |
| Slots 3 to 5 | PCI devices 3 and up | established (MACE spec p. 157, 166) |
| GBE | `0x16000000`, interrupts CRIME bits 16-19 | established |
| Boot flash | `0x1fc00000`, eight aliases of a 512 KiB part | established (MACE spec; `o2-prom-rom.md`) |

Every device a boot needs is inside the first 512 MiB of physical space, so a
32-bit HAL reaches all of them through KSEG1 (established, CRIME spec p. 47).
The PROM image places its own firmware text at physical 16 MiB (KSEG0
`0x81000000`) and copies a diagnostic block to `0xa0004000` (observed: public
decompiler notes, `ip32prom-decompiler` `ca3dda3`, `doc/reverse-engineering.md`);
an own firmware chooses its own placement.

## 3. Device byte order and access width

| Target | Required access | Source |
|---|---|---|
| CRIME CPU interface (`0x14000000`-`0x14004048`) | aligned 64-bit only | established: CRIME spec PDF p. 113; the memory-control and renderer registers are marked "?" there |
| MACE peripheral controller, audio, PS/2, I2C, timers, Ethernet | 64-bit registers on 64-bit boundaries | established: MACE spec p. 122; QEMU `mace.rst` |
| MACE PCI bridge registers, CONFIG_DATA | 32-bit aligned (config data also byte and halfword) | established: MACE spec p. 162 |
| GBE | 32-bit, uncached, no other widths | established: GBE 1.1 spec p. 34 |
| Super I/O UARTs, RTC | byte | software expectation: Linux `ip32-platform.c` |
| PCI memory/I/O windows | byte to 32-bit | software expectation: Linux `pci-ip32.c` |

A 32-bit NT HAL can do 64-bit accesses: doubleword operations are always valid
in kernel mode whatever KX says (NEC VR5000 UM printed p. 147 and p. 171,
established), through LD/SD or LDC1/SDC1. Whether NT's trap frame saves the
upper halves of integer registers, so an interrupt during the sequence could
lose them, is **unknown** here. The safe shape is to mask interrupts around
each access.

**Byte order seen from a little-endian CPU.**

- A 64-bit load or store carries the same 64-bit pattern on SysAD in both
  modes, so the 64-bit-only registers are byte-order neutral at the processor
  bus (inferred from NEC VR5000 UM Table 15-14, printed p. 277, which
  differs only for sub-doubleword transfers).
- For sub-doubleword accesses the processor chooses opposite SysAD lanes by
  endianness: a word at address mod 8 = 0 uses `63:32` big-endian and `31:0`
  little-endian (established, NEC Table 15-14). Whether CRIME re-steers lanes
  for MACE's 32-bit registers, GBE and PCI space when its Big_Endian input is 0
  is **unknown**.
- All traffic between CRIME and MACE is big-endian and "no support is
  available for switching endianness within the CMI" (CRIME spec PDF p. 66-67
  and MACE spec sec. 10.1.1.1, established). GBE data is "always sent in big
  endian order" and DMA pixel formats are "big endian only" (GBE and MACE
  specs, established).
- Linux IP32 is big-endian only (`SYS_SUPPORTS_BIG_ENDIAN`, `DMA_NONCOHERENT`,
  `R10000` available only under `BROKEN`; linux-mips `c9bace5bce3e`
  `arch/mips/Kconfig`, software expectation). No public driver exercises a
  little-endian IP32.
- PCI bus-master DMA has two views of RAM at PCI addresses in the low 2 GiB:
  one "native", one byte-swapped for sub-64-bit transfers (CRIME spec PDF
  p. 51-52, MACE spec sec. 9.3, established). With a little-endian CPU and
  little-endian PCI devices the native view is the plausible match; this is
  **inferred**, because "native" is defined relative to CRIME's memory
  system order and nothing shows that order follows the CPU strap. QEMU's
  model currently makes the `0x40000000` view the swapping one as an
  approximation (`mace.rst`), which would need re-derivation.

So 64-bit-only registers are safe in principle; every 32-bit and byte access
to MACE, GBE and PCI is a lane-steering question that only hardware can
answer.

## 4. Interrupts, timers, DMA and cache

| Area | What a HAL has to handle | Rating |
|---|---|---|
| CRIME interrupt controller | 32 causes in status/enable/hard/soft registers at `0x14000010`-`0x14000028` (64-bit): MACE bits 0-15 (Ethernet 3, super I/O 4, misc/RTC/PS2/timers 5, audio 6, PCI error 7, PCI inputs 8-15 with the two SCSI controllers on 8 and 9), GBE edge causes 16-19, CPU error 20, memory error 21, renderer 22-27, software 28-30. | established: CRIME spec PDF p. 106-111; Linux `ip32-irq.c` table |
| CPU interrupt lines | CRIME 1.1 raises every cause on one line, IP2. CRIME 1.5 groups causes onto IP2-IP6 for R10000. The owner's R5000 module most likely has CRIME 1.1; QEMU's O2 model defaults to the 1.1-style single line. | single-line IP2: software expectation (Linux comment "crime 1.1 all interrupts; crime 1.5 ???"); module revision: inferred |
| CPU timer | Count/Compare on IP7. On the R5000 Count advances at half the pipeline clock; a 200 MHz part calibrates at about 100.25 MHz. Enabling needs boot-mode bit 11 clear. | software expectation: Linux `CEVT_R4K`, `ip32-irq.c`; observed: public Linux boot report (`docs/datasheets/o2-r5000-module.md`); established: NEC Table 10-1 |
| Other clocks | CRIME timer at `0x14000038` (about 66.67 MHz, low 32 bits), MACE UST at `0x1f340000` (960 ns tick). Linux calibrates against the CRIME timer. | established: CRIME spec PDF p. 119; MACE spec p. 147; Linux `ip32-setup.c` |
| DMA | No hardware coherence for I/O: the CRIME spec says coherent I/O is not supported, and MACE's PCI read-ahead lines are "virtual". Drivers must flush, invalidate and keep CPU and device apart in time. NT's R4000 HALs are written for non-coherent DMA, so the model fits; MACE has no scatter/gather map registers, so a HAL adapter object needs either bounce buffers or physical addressing. | established: CRIME spec PDF p. 51-52, 91; MACE spec PCI bridge text before sec. 9.3; HAL fit: inferred |
| R5000 caches | 32 KiB I and D, two-way, 32-byte lines; 1 MiB external secondary cache, physically indexed and write-through, enabled by Config.SE (bit 12). It can be invalidated only a 4 KiB page at a time or flushed whole; there is no hit-writeback for it. NT's kernel cache-sweep code must support these R5000 operations or run with SE clear. | established: NEC UM printed p. 74-75, 129-131; software expectation: Linux `sc-r5k.c`; NT acceptance of PRId implementation 0x23: **unknown** (sibling study) |
| R10000 hazard | Speculative loads of coherent addresses can break DMA buffers. SGI's mitigation is a CRIME "juice" check, DMA buffers outside the first 8 MiB, kernel using non-coherent TLB attributes. Linux marks R10000 on IP32 `BROKEN`. The owner's R5000 is not affected; QEMU models no speculation, so the hazard cannot appear in emulation. | established: CRIME spec PDF p. 93-94, 115; software expectation: Linux Kconfig; QEMU: inferred |
| Reset cause | Watchdog at `0x14000030` ends in a cold reset on CRIME 1.5. | established: CRIME spec PDF p. 118 |

## 5. Display at boot

- GBE reads a **tiled** frame buffer: 64 KiB tiles, each 128 rows of 512
  bytes, pointed to by a list in main memory. Tile width in pixels is 512, 256
  or 128 at 8, 16 or 32 bits per pixel. A 1280 x 1024 x 32 frame is exactly 10 x
  8 tiles. Formats: RGB8 (red in the top byte, a pad byte last), RGB5, RGB4,
  RG3B2, I8, I12; overlay is 8-bit index. All GBE register access is 32-bit
  uncached. Established: GBE 1.1 spec p. 13-14, 34 via QEMU `gbe.rst`.
- Within a 256-bit memory row pixels are "big endian" with the least
  significant word as the leftmost pixel. Read literally on a big-endian bus
  this puts the leftmost pixel at the highest address; QEMU's model chose the
  opposite. **Unknown**; a dump of a real frame buffer beside the screen
  would settle it. A little-endian CPU also writes bytes in the opposite
  order, so component order needs a software swap (inferred).
- **What NT needs.** Early text (the loader's output and, after hand-off, a
  bugcheck screen) can go to a serial port: the ARC layer supplies the loader
  console and the HAL owns `HalDisplayString`. A graphical session needs a
  video miniport and display driver for GBE. None exists in any source I
  found. Because tiles are 512-byte rows that jump 64 KiB to the next tile,
  there is no linear stride. The driver must keep a linear shadow and blit
  into tiles (CRIME's memory transfer engine might help), or lay out tile
  lists and write pixels with a custom address function. **Inferred**
  from the tile format; the NT video driver interface is not checked here.
- **Boot display state.** The stock PROM brings GBE up for its graphical
  console. A cold reset resets the machine, so a firmware that follows a
  mode switch must program GBE itself (CRIME memory, tile list, timing,
  colour map). QEMU's GBE model and `o2-gbe-scanout.md` are the register
  reference.

## 6. Emulator side

State at `origin/sgi-origami` `31bd5b20a136` (read with `git show`):

| Item | Finding | Rating |
|---|---|---|
| Target builds | `mips64-softmmu` is big-endian and has the SGI devices and the `o2` machine; `mips64el-softmmu` has none (`SGI_DEVICES depends on TARGET_BIG_ENDIAN`; `SGI_O2_ROM` likewise). | observed |
| CPU byte order | MIPS CPU has a runtime `big-endian` property; Config0.BE is set from it and the translator takes memory order from `Config0.BE` (`mo_endian_env`). The big-endian binary can therefore run a little-endian CPU with `-cpu X,big-endian=off`. | observed in `target/mips/cpu.c`, `internal.h`; behaviour untested |
| Status.RE | Writes log "unimplemented". | observed (`cp0_helper.c`) |
| R10000 mode word | `reset-mode` is accepted only if its bit 15 matches `big-endian`; the O2 machine fixes the word to `0x00198603` and refuses a user word. | observed (`r10k_cpu.c`, `o2.c`) |
| O2 machine | Forces `big-endian=true`, admits only R10000 (and R12000 for O2+), exactly 1 GiB, a complete 512 KiB flash image. R5000 is refused. | observed (`o2.c`, `ip32.rst`) |
| R5000 | A functional R5000 CPU exists with PRId `0x00002321`. The factory module is held: EC and EP mode inputs and the exact part are unresolved. | observed (`target/mips/r5000.c`, `o2-r5000-module.md`, `o2-cpu-implementation.md`) |
| Devices | Every MMIO region declares an explicit device byte order (no native-endian regions in `crime`, `mace`, `o2` and the helpers), so QEMU swaps by access and a little-endian CPU sees byte-invariant memory. | observed |
| Lane semantics in device code | MACE's PCI window applies a byte-lane swap for 1-byte accesses and config-data lane mirroring written for a big-endian CPU. With a little-endian CPU the guest would see big-endian lane semantics with swapped words: a choice, not hardware knowledge. | observed (`mace.rst`); correctness: unknown |
| CRIME | Control register reads `0x120` (`0x100` in the legacy profile), bit 8 = big-endian; cold-reset and watchdog writes are rejected. | observed (`crime.rst`) |
| PCI DMA views | `pci-native-word-swap` makes the `0x40000000` view the swapping one, tuned for a big-endian CPU. | observed |
| Stock PROM | Runs on the R10000 product to the maintenance menu and boots IRIX 6.5.30 to a desktop. No R5000 run exists. | observed (`docs/NOW.md`, boot logs) |

How hard is a little-endian O2 here:

1. CPU core: no work expected beyond selecting the property (observed
   support, untested).
2. Machine: allow `big-endian=off`, derive the R10000 mode word with bit 15
   clear or admit R5000, and flip CRIME's endian bit read. Small changes, but
   the product contract bars unreviewed mode words.
3. Device lane semantics and DMA views: unknowable from emulation; each must be a
   labelled approximation with a discriminating test, and there is no hardware
   capture to anchor them.
4. Firmware: the flash must hold little-endian code. The stock image will not
   run, so every guest test needs the new firmware first.
5. A "shim switches the CPU" chain can be modelled only by inventing a
   mechanism (a mode latch consulted on CRIME cold reset). It is not a
   hardware behaviour and would have to be labelled an approximation; it
   also still leaves the flash big-endian, so the reset would run big-endian
   firmware in little-endian mode unless the model hands over without a real
   reset.
6. R5000 admission: the open module work (EC/EP inputs, secondary-cache
   operations the stock PROM uses) is a prerequisite for any R5000 O2 boot,
   with or without little-endian support.

QEMU's build split (BE and EL) is not the obstacle; the board is not wired
for the EL target at all.

## 7. The PROM

**What the shim could depend on (observed or software expectation).**

- Image layout: five sections (`sloader` at the reset vector, `env`, `post1`,
  `firmware`, `version`), each with a checksum header; the main text and data
  are copied to KSEG0 at `0x81000000`, and `post1` has a block copied to
  `0xa0004000`. Observed: public decompiler notes (`ip32prom-decompiler`
  `ca3dda3`); the shipped 6.5.30 image is 431,872 bytes, SHA-256
  `11230c353cb14fcc50ede286df228e169e32fc9e5a2206276ae29c259fafb23c`.
- CPU-type dispatch: the reset code tests the processor implementation byte
  in PRId against `0x23` (R5000), `0x28` and `0x27`, and takes a separate path
  for anything else (the R10000 family). So the stock PROM has R5000 support.
  Observed: static reading of image offsets `0x9f0` and `0x1ad8`; no
  decompiled text is reproduced here.
- ARCS: a system parameter block with signature "ARCS" and a firmware
  vector (load, invoke, exec, halt, restart, console I/O, memory descriptors,
  configuration tree, environment, time). SGI's ARCS numbers memory types
  differently from the ARC standard (Linux carries both enumerations), so an
  ARC client needs translation. Software expectation: Linux `sgiarcs.h`,
  `fw/arc/init.c`.
- Disk boot: the PROM reads a loader from the disk's SGI volume header
  (`boot -f` with a device path, or the `OSLoader`/`OSLoadFilename`
  variables) or fetches over BOOTP/TFTP. Executables are ELF32 or ECOFF.
  Software expectation: NetBSD `boot.8`, `sgivol(8)`.
- Hand-over: the loaded program is entered with argument count, argument
  vector and environment in the first registers and ARCS in memory, and uses
  the PROM's memory descriptors and console. Software expectation: Linux
  `prom_init`.

**Why the shim cannot be small.** After a reset into little-endian mode, the
flash executes big-endian instructions as a different program, and the PROM's
services are unreachable. Anything the stage after the switch needs from
hardware (read a FAT partition with `osloader`, print, read the clock)
has to be carried by the shim or by RAM contents set up before the switch.
Memory contents set up before a cold reset are not a dependable carrier:
the reset restarts the memory controller and the PROM re-runs its own
memory setup (the quick-boot path is "NOT supported", CRIME spec PDF p. 220;
whether RAM contents survive is **unknown**).

**What a little-endian ARC firmware must do**, by what the stock PROM
does: CPU and cache initialisation per module type; CRIME memory-bank and
MACE initialisation with 64-bit accesses; memory probe; GBE console; PS/2
keyboard; serial; RTC and NVRAM environment; PCI scan and an AIC-7880
driver; filesystem readers (volume header, EFS/XFS, ISO 9660; NT needs FAT)
and loaders; BOOTP/TFTP; configuration tree; memory descriptors; the
firmware vector. For NT, the ARC calls the loader uses and the
configuration-tree entries the HAL expects are the sibling study's output.
Nothing here verifies them.

**A port of SGI's PROM.** The firmware proper was compiled as 32-bit MIPS
II code; it is data-layout dependent: on-disk volume header and filesystem
structures, ARCS structures, environment storage, network and ring
descriptors, and string access by byte and halfword. Swapping each 32-bit
word of the image keeps every instruction word intact but breaks every byte
and halfword access and every unaligned-word access, and the offsets are not
static, so this does not work. A real port is a rebuild from source for
little-endian with a data-layout audit. The source is the restricted IRIX
tree (`IP32prom`), which this project does not let implementers read, and
which may not be committed. The PROM binary is also not in the repository.
Rating: not available to this project. A binary-derived patch tool is
infeasible for the reason above. The permitted route is a clean-room
firmware from the CRIME/MACE/GBE specifications, the public ARC
documentation and our own reverse-engineering notes.

## Smallest experiments

| Blocker | Experiment | Where |
|---|---|---|
| B1 | Photograph the owner's R5000 CPU module with the system powered off and unplugged: board number, any serial PROM near the CPU, the CPU marking. No reads, no software. This identifies whether the module has a replaceable mode PROM like the RM5271 module. | real, passive; proposal, needs owner agreement |
| B1 | Optional, only with agreement: from the PROM command monitor, two 64-bit reads at physical `0x14000000` (ID, hard-wired) and `0x14000008` (control). The spec lists neither as read-sensitive; the control register's reset bits are written, not read, to take effect. They reveal the CRIME revision and the endian bit CRIME sees. Value is low; I have not confirmed the monitor can issue a 64-bit physical read. | real, read-only proposal |
| B3 | None possible in emulation. A hardware answer needs a little-endian module; a module stream captured with a logic analyser would also help. Search the Library for the module schematic or CRIME pin strapping first. | document search, then hardware |
| B7 | In a throwaway QEMU worktree, patch `o2.c` locally (not committed) to accept `big-endian=off` with the existing R10000 and its mode word with bit 15 clear. Boot a hand-assembled little-endian flash image: fetch from `0xbfc00000`, one 64-bit load of CRIME ID, one byte write to the UART at `0x1f390000`, store results to RAM, read Config0. Settles: little-endian TCG on this machine, CRIME read-back, the byte-lane choices as implemented. It settles nothing about hardware. | emulator |
| B2/B4 | Same image extended into a minimal little-endian ARC stub: serial console, a memory-descriptor table, the vector. Run the NT loader (sibling study) against it to learn which calls it needs. | emulator |
| B5 | Use QEMU's GBE with a little-endian CPU to write a test pattern through a tile list and compare against the model's own scanout. Confirms only the model. | emulator |
| B6 | Nothing to test; it follows from the map. The sibling study decides if NT can live with a 256 MiB KSEG0. | document |

## Unknowns that remain

- Where the R5000 module gets its endian setting, and whether the BigEndian
  pin is tied.
- Which CRIME revision the owner's R5000 O2 has.
- Little-endian lane behaviour of CRIME, MACE and GBE for sub-doubleword
  accesses.
- Whether RAM contents survive a CRIME cold reset.
- Pixel order within GBE's 256-bit row.
- NT's acceptance of PRId `0x23`, its cache-sweep operations for the R5000
  secondary cache, trap-frame width and PTE width (sibling study).

## Sources

Launcher at `fc14e9c57f66`, QEMU `origin/sgi-origami` `31bd5b20a136`.

- CRIME 1.5 Specification rev 0.3 (June 2, 1997), `docs/library/cache/sgi-hw/o2-CRIME-spec.pdf`, SHA-256 `5420aa06a28f0a696e79512b03bf7cc9ebd5f0bbcd432ac2c79daaa9bf48c925`. PDF page numbers throughout.
- MACE I/O ASIC Specification 2.0, `.../o2-MACE-spec.pdf`, SHA-256 `ecbb68807837ee71dffe6296331f6477f7b0990a4d459f9ec4e6e0d15cd748aa`.
- GBE 1.1 specification, `.../o2-GBE-spec.pdf`, SHA-256 `cc9e14e1a70d03eabd35ef27aa96a810c4c17840ecedb7a6bf9883cef3a527e7`.
- NEC VR5000/VR5000A User's Manual U11761EJ6V0UM, `docs/library/cache/mips/nec-vr5000-user-manual-200104.pdf`, SHA-256 `345788012998e69d74ae9e1a583734dc4bf4eaa655f3744b24269a89fb757915`. Printed page numbers.
- RM7000C upgrade report, `docs/library/cache/o2/sgidepot-rm7000c-cpu-upgrade-report.html`.
- Launcher: `docs/datasheets/o2-r5000-module.md`, `r5000.md`, `o2-r10000-module.md`, `o2-prom-rom.md`, `o2-crime-base.md`; `docs/plans/o2-cpu-implementation.md`; `docs/NOW.md`.
- QEMU `docs/system/mips/sgi/ip32.rst`, `hardware/crime.rst`, `hardware/mace.rst`, `hardware/gbe.rst`; `hw/mips/sgi/o2.c`; `hw/mips/Kconfig`; `target/mips/cpu.c`, `internal.h`, `r10k_cpu.c`, `r5000.c`.
- Linux-MIPS `c9bace5bce3e`: `arch/mips/Kconfig`, `sgi-ip32/ip32-irq.c`, `ip32-reset.c`, `ip32-platform.c`, `include/asm/ip32/crime.h`, `mace.h`, `include/asm/sgiarcs.h`, `fw/arc/init.c`, `mm/sc-r5k.c`. Linux `db2ddb871435` for `crime.h`.
- NetBSD `07004b2a9dac`: `share/man/man8/man8.sgimips/boot.8`.
- `ip32prom-decompiler` `ca3dda3`, `doc/reverse-engineering.md` (method only; no code taken).
- The shipped 6.5.30 `ip32prom.image`, read statically through the firmware registry path; two facts recorded, nothing reproduced.

Exposure: no restricted IRIX source was opened. One Library search returned
restricted-source hits with snippets (one line of a manual page about the
bootstrap loader); I did not open them and used none of that text. No guest
was launched, no QEMU file was edited, nothing was committed.
