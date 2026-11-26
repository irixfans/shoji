# Windigo: the NT 4.0 platform layer for the SGI Indigo R4000 (IP20)

Status: design, not implemented, unreviewed. It is the Indigo counterpart of the [Windy design](windy-nt-platform.md) for the
Indy and Indigo2, follows its structure and reuses its toolchain, boot chain, shared crates and milestones wherever the boards
agree. This document says only where the Indigo differs and what that costs. The boot chain is the [plan's](../plan.md): SGI's
PROM stays, a big-endian stub on a volume-header disk moves a RAM bank to physical 0, the PROM's own flip routine restarts the
CPU little-endian, and a reset-path patch hands control to a little-endian layer of the development-only ARC loader (`devarc`).
Firmware route (owner direction 2026-11-26): as the Indy, the stock PROM on a modified chip with the hook (target; no emulator models an
Indigo yet) and a rebuilt PROM later; see [authentic-firmware, section 1.2](authentic-firmware.md#12-the-near-term-rung-chain-loading-from-the-stock-prom).
Names are placeholders until the owner names them. The R3000 Indigo (IP12) is out of scope: it has no MC, and NT 4.0 needs an
R4000-class CPU.

Ratings are the six of QEMU's SGI manual pages: **established** (a published specification or a shipped header states it),
**observed** (a shipped binary, capture or run shows it), **software expectation** (a public driver or the shipped PROM assumes
it), **inferred**, **approximation** (a stated model choice) and **unknown**. Choices carry no rating. Sources:

- "chips" is the chips repository at `cf407188`: `platforms/ip20/` (board, address map, interrupts, GIO, serial, PROM
  software), `devices/mc`, `devices/hpc1`, `devices/int2`, `devices/dp8573a`, `devices/wd33c93` and the matching `questions/`
  pages.
- "PROM" is the IP20 PROM 4.0.5D Rev A (070-8116-004) and 4.0.5G Rev B (070-8116-005), as the chips PROM page reads them;
  addresses are 4.0.5D unless marked.
- "MC" is the MC chip specification, revision 1.15, as the chips MC page cites it.
- "Windy" is the Windy design and [its notebook](../notebooks/windy.md); "iris" is the emulator at `750ae7379`; "QEMU" is
  the `sgi-origami` branch at `ef0dfe233d2`.

Nothing was built or run for this design. No Indigo is in the project's hands, so every hardware statement rests on
documents, shipped binaries and public drivers.

## 1. Verdict and shape

**Plausible, on the same conditions as the Indy, plus three of its own.** The Indigo shares the Indy's MC, CPU family,
WD33C93, Seeq 8003 and Z85C30 parts and its byte-order mechanism. Its PROM carries the same flip-back. It differs in its I/O
controller (HPC1 instead of HPC3), interrupt controller placement (INT2 inside the HPC1 window), clock chip (DP8573A),
keyboard (a serial keyboard on a Z85C30, no 8042), graphics (LG1 or the GR2 Express family, not Newport) and emulator support
(none). The three new conditions:

1. **HPC1 DMA byte order.** If the on-board part is a plain HPC1 without the endian register, DMA payloads and descriptors
   stay big-endian and software must swap them (section 3). A public boot log suggests at least one shipped board has such a
   part.
2. **Keyboard and mouse need a new port driver.** Stock `i8042prt` has nothing to talk to.
3. **No emulator runs an Indigo.** Every milestone waits for a new machine model.

| Piece | Role | From Windy, adapted or new |
|---|---|---|
| HAL (`hal.dll`) | the 69 exports; IP20 values | adapted: Windy's HAL with an IP20 board module |
| WD33C93 ScsiPort miniport | disk and CD over HPC1 SCSI DMA | adapted: chip layer shared, DMA layer new |
| Display miniport | LG1 or GR2, shadow frame under stock `videoprt.sys` and `framebuf.dll` | new |
| Keyboard and mouse port driver | SGI serial keyboard and mouse on Z85C30 channels | new |
| Seeq NDIS miniport | after the desktop | adapted: Seeq layer shared, HPC1 ring new |
| BE stub, Indigo layer of `devarc` | boot chain | adapted: same shape, new hashes, addresses and devices |

Build, toolchain, `.pdata` tool, `nt-bindings`, `hal-common`, loops and install-image builder are Windy's unchanged. Target:
little-endian MIPS III, 32-bit pointers, soft float.

## 2. The machine as NT sees it

| Physical | What | Rating, source |
|---|---|---|
| `0`..`0x7ffff` | 512 KiB alias of the first 512 KiB at `0x08000000` | established (MC map; chips address map). Eclipsed by a bank at base 0: unknown |
| `0x80000`..`0x07ffffff` | EISA I/O and memory in the MC's map; the Indigo has no EISA bus | established for the chip; what an access returns on this board: unknown |
| `0x08000000`..`0x17ffffff` | low RAM window, 256 MiB; KSEG0 `0x88000000` | established (PROM placement; MC) |
| `0x1f000000`..`0x1f3fffff` | graphics slot: GR2 at the base, LG1 at `0x1f3f0000` | established (chips GIO page) |
| `0x1f400000`, `0x1f600000` | GIO32 option slots 0 and 1 | established |
| `0x1fa00000` | MC; RPSS counter `+0x1000` | established |
| `0x1fb80000` | HPC1 window, 512 KiB: Ethernet DMA `+0x08`..`+0x5c`, SCSI DMA `+0x88`..`+0x9c`, endian and revision `+0xc0`, Seeq `+0x100`..`+0x11c`, WD33C93 `+0x120` and `+0x124`, auxiliary and NVRAM byte `+0x1bc`, INT2 and 8254 `+0x1c0`..`+0x1ff`, Z85C30 blocks `+0xd00`, `+0xd10`, `+0xd20`, DP8573A `+0xe00` | established (chips HPC1 page, from the shipped header and both PROMs) |
| `0x1fbd0000` | board revision word | established |
| `0x1fc00000` | boot PROM, 512 KiB image | established |
| `0x20000000`.. | high RAM window, up to 128 MiB | established; not in KSEG0, out of scope |

Every device is below 512 MiB, so the HAL uses KSEG1 and no TLB entries, as Windy. The board wires three banks (12 SIMM
sockets in groups C, B, A), 4 to 128 MiB each, 384 MiB at most; the PROM places banks largest first from `0x08000000`
(established, chips board page). NT needs RAM at page 0 and a free block at 6 MiB; the stock map has neither (section 7).

## 3. Byte order

### 3.1 Can software flip it

**Yes, as on the Indy.** The MC loads the CPU's mode bits from a serial EEPROM on the CPU board and restarts the CPU when
software sets `WR_ST` (CPUCTRL0 bit 16); the IP20 PROM's own routine (4.0.5D `0xbfc01320`, 4.0.5G `0xbfc01390`) reads EEPROM
word 0 through MC `+0x30`, XORs `0x8400`, writes it back and stores `0x10000` to MC `+0` (established as code; that the restart
re-reads the EEPROM is a software expectation, as on the Indy). The routine uses only word accesses, the lower (little-endian)
MC addresses and one HPC byte pair, so a big-endian stub can call it.

**The PROM needs the reset-path patch.** The reset routine at `0xbfc003c0` writes Config, tests bit 15 at `0xbfc003e8` and, if
the CPU came up little-endian, calls the flip at `0xbfc003f4`, which restarts it big-endian (established; identical in 4.0.5G
apart from the call target). The patch is Windy's: redirect that call to a hook that, when the hand-off marker is present,
rewrites `MEMCFG` and CPUCTRL1 and jumps to the layer, and otherwise runs the stock flip. Free space for the hook in the 512 KiB
image: **unknown** (on IP24 1.5 KiB was found). The patch is applied at load time to a user-supplied image identified by
SHA-256; two images are known.

Two more things in the stock path, both after the patch point and so not run: the reset path clears the HPC1 endian register
when its bit 0 is set (`0xbfc003fc`), and a later start-up step (`0xbfc08e00`) sets its five low bits for a little-endian CPU
(established). The PROM's NT defaults (`osloader.exe`, `\nt\system\ntoskrnl.exe`, `scsihostid` 6) are applied only on a
little-endian CPU that the reset path never lets through, and its loader refuses to execute little-endian images (established).
SGI's NT work on this PROM is therefore a pointer, not a path: Windigo uses none of it.

### 3.2 Which chips are bi-endian

| Block | Little-endian CPU | Rating |
|---|---|---|
| CPU | mode from the EEPROM, as above | established mechanism; the Indigo module's EEPROM word layout is the same XOR, inferred |
| MC registers | each answers at two words; little-endian uses the lower (`+0`, `+8`); the wrong one bus-errors | established (MC 5) |
| MC `LITTLE` | CPUCTRL0 bit 18, loaded from the EEPROM; must match the CPU | established (MC 5.1; the chips MC review settles bit 18 against Linux's bit 17) |
| MC HPC byte order | CPUCTRL1 `hpc_fx` (bit 12) fixes the HPC's DMA order and `hpc_little` (bit 13) chooses it. The PROM writes `0x1016` (fixed, big). The layer writes `0x3016` | bit names established (shipped header, as the chips PROM page reads it); that `hpc_little` = 1 makes an HPC1 DMA byte stream land in address order for a little-endian CPU: **inferred**; whether it also swaps descriptors: unknown |
| HPC1 PIO | the shipped header gives every byte register two addresses, one per byte order, naming the same lane | **established**, better than the Indy's inferred lane |
| HPC1.5 endian register `+0xc0` | bit 0 CPU, 1 Ethernet, 2 SCSI, 3 parallel, 4 DSP; set means little-endian; bits 7:6 revision, 1 for the 1.5 | established (header; IRIX and the PROM set `0x1f` for a little-endian CPU) |
| Plain HPC1 | no endian register effect: DMA stays big-endian. The PROM's fallback when the register store faults is a software 32-bit swap of Ethernet buffers | PROM behaviour established; that a plain HPC1 has no register is inferred |
| LG1 (REX1), GR2 (HQ2, RE3) | GIO32 word registers; no document reached states their behaviour toward a little-endian CPU | **unknown** (risk 4) |

**Which HPC the board carries.** An OpenBSD boot log of an R4000 Indigo prints "SGI HPC1", from a driver that prints "HPC1.5"
only when bits 7:6 of `+0xc0` read 1 (observed, a published capture; chips HPC1 page). The MC specification names the Indigo's
part "HPC1.5". The two disagree. So `ip20hw` supports both: the HAL makes the guarded byte store the PROM makes, reads bits
7:6, and on a 1.5 sets `0x1f` and swaps nothing; otherwise it runs **swap mode**: descriptors are written word-swapped and
payloads pass through a bounce buffer with a 32-bit swap. Swap mode costs a copy per transfer and rules out direct scatter/gather
for SCSI; it is correct either way, so the first build ships it and turns it off by probe result.

### 3.3 Access rules

| Access | Primitive | Rule |
|---|---|---|
| MC register | `mc32(off)` | `lw`/`sw` at `off & !4`, value as is (shared with Windy) |
| HPC1 DMA registers, descriptors | `read32`, `write32` | word access; descriptor words swapped in swap mode |
| WD33C93 address and data | `dev8(lane = 1)` | byte at word `+1` (bits 15:8; big-endian `+2`) |
| Seeq, Z85C30, DP8573A, INT2, 8254, auxiliary byte | `dev8(lane = 0)` | byte at word `+0` (bits 7:0; big-endian `+3`) |
| Parallel status | `dev8(lane = 2)` | not used |

The WD33C93's lane differs from every other byte device's (established: header addresses `+0x122` big-endian and `+0x121`
little-endian). Windy's `dev8` assumes lane 0, so the shared chip code takes the lane from the port.

## 4. The HAL

Everything in Windy section 4 that is not HPC3, IOC, INT3 or Newport applies. IP20 values:

### 4.1 Initialisation

As Windy 4.1 with these changes. Board: no system-ID register; the root node says IP20, and the HAL reads the board
revision (`~word & 0x7000) >> 12` at `0x1fbd0000`) and, at 2 or more, enables MC parity reporting as the PROM and IRIX do
(established). MC revision from `SYSID` low nibble, logged: A is 0, B 1, C at least 3 (established for A and B; C inferred).
On revision 0 every MC store is followed by a dummy read, as the PROM does after nearly every store (established for the PROM's
habit; the kernel limits it to revision 0). HPC revision probe and endian set-up (3.2). `KeNumberTbEntries` 48.

### 4.2 Interrupts

INT2 sits in the HPC1 window; its six outputs go to the MC, which writes Cause bits (established, MC 2.8). Little-endian
addresses: local 0 status `0x1fb801c0`, mask `0x1fb801c4`; local 1 status `0x1fb801c8`, mask `0x1fb801cc` (byte, lane 0;
established from the header's big-endian `+3` addresses and the lane rule).

| CPU line | Source | IRQL | HAL use |
|---|---|---|---|
| IP2 | INT2 local 0 | 3 | demultiplexer |
| IP3 | INT2 local 1 | 4 | demultiplexer |
| IP4, IP5 | 8254 counters 0 and 1; acknowledged by writing 1 or 2 to the timer-clear byte (big-endian `0x1fb801e3`) | 5 | quiesced, spurious handler |
| IP6 | bus error | 6 | decode MC error registers, bug-check |
| IP7 | Count/Compare | 7 | system clock |

| Source | Group, bit | Vector | Used |
|---|---|---|---|
| GIO line 0, graphics FIFO | local 0, 0 | `0x20` | masked |
| Parallel | local 0, 1 | `0x21` | masked |
| WD33C93 | local 0, 2 | `0x22` | yes |
| Seeq Ethernet | local 0, 3 | `0x23` | later |
| Graphics DMA done | local 0, 4 | `0x24` | masked |
| Z85C30 chips, ORed (keyboard, mouse, serial) | local 0, 5 | `0x25` | yes |
| GIO line 1, option cards | local 0, 6 | `0x26` | masked |
| AC fail | local 1, 5 | `0x2d` | logged |
| GIO line 2, retrace | local 1, 7 | `0x2f` | masked |

Bits are established (chips interrupts page, shipped header and kernel objects). There is no mappable group, so Windy's third
demultiplexer goes. Keyboard, mouse and both serial ports share one line, which suits one port driver that owns the keyboard
and mouse channels; the serial connectors stay with the debugger. Clearing is at the device. The 8254 on the Indigo is a working
interrupt source (IRIX's scheduler clock, established), unlike the Indy's; Windigo still clocks from Count/Compare to keep
Windy's clock code, with counter 0 on IP4 as the fallback.

### 4.3 Clock

Count/Compare on IP7, 10 ms, Windy's code. Count runs at half PClock: 50 MHz on the 100 MHz R4000, 75 MHz on the 150 MHz
R4400 (inferred from the R4000 manual and the board clocks, chips board page). Calibration against the 8254 at 1 MHz (the
PROM times its CPU-speed probe against a 1 MHz 8254 count: established; which counter it uses was not read), cross-checked against the MC RPSS counter (100 ns at
the reset divider).

### 4.4 Caches

Every Indigo module seen has a secondary cache: R4000SC, 8 KiB primary I and D, or R4400SC with 16 KiB each, and 1 MiB unified
secondary (observed, four published `hinv` captures; whether an R4000PC shipped: unknown). So the Indigo starts at Windy's
**class B**, which the Windy notebook already exercised on iris's R4400SC: a type-7 secondary-cache node in the ARC tree, or the
PCR reports size 0; page colours keep the virtual index bits the CPU records as PIdx, or `memmove` takes
DATA_COHERENCY_EXCEPTION (observed on iris for the R4400SC). For an 8 KiB direct-mapped primary that is bit 12 alone (inferred
from the cache geometry). Primary line 16 bytes (the PROM's assumption; strapped value unknown); secondary line strapped and
unknown, so the HAL reads Config.SB. DMA is not coherent; `HalFlushIoBuffers` writes back and invalidates both ways, as Windy.

### 4.5 DMA

HPC1 descriptors differ from HPC3's (established, chips HPC1 page): word 0 flags and a 13-bit count (8191 bytes at most), word 1
end-of-chain in bit 31 and a 28-bit buffer address, word 2 next descriptor, word 3 software; 16-byte slots. Bus address =
physical address with 28 bits of reach, so all of the low window and a bank at base 0 are reachable; memory at `0x20000000` is
not (unknown how IRIX reaches it; it bounces SCSI transfers above 128 MiB). `HalGetAdapter` reports a 28-bit master; with RAM
capped below 256 MiB in the memory list (section 7) nothing bounces for reach. One descriptor per page run, as Windy.

### 4.6 Display for boot text

`HalDisplayString` writes to serial channel B of the second Z85C30 (the PROM console, `0x1fb80d10`, lane 0; established) from
milestone 3. Graphics text waits for the display work (5.4): on LG1 and GR2 the HAL has no simple pixel path until that work
settles the board's command interface.

### 4.7 Restart, RTC and NVRAM

Restart `WR_ST` with the hook rewriting `MEMCFG` and CPUCTRL1, return to PROM `SIN`, as Windy (same MC). Halt: the R4000
board's power control is bit 4 of the byte at `0x1fb801df` big-endian, polarity unknown; the HAL prints "safe to turn off" and
spins until it is settled.

**RTC.** National DP8573A at HPC1 `+0xe00`, one byte register per word, BCD hundredths to years, a register-select bit for the
control page, time-save RAM for a consistent read (established, chips clock page from the data sheet). New code: about the size
of Windy's DS1386 driver. Year pivot: what the PROM writes decides it; unread (unknown).

**Boot variables.** A 256-byte FM93CS56-class EEPROM bit-banged through the HPC1 auxiliary byte, layout revision 6, 25 records
(`OSLoader` 18 bytes, `OSLoadFilename` 28, `OSLoadOptions` 12; established). Too small for NT paths, as on the Indy, so Windy's
decision carries: NT's variables live in a FirmwarePermanent page seeded from the volume-header disk; the PROM's block and
`eaddr` are read, never written.

## 5. Drivers

### 5.1 SCSI

**A ScsiPort miniport** with Windy's WD33C93 command layer and a new HPC1 channel layer. Chip ports at `+0x120` and `+0x124`, lane 1.
Clock select 2 (16 to 20 MHz) and selection timeout `0x40`, as the PROM writes (established; crystal unknown). Chip revision
unknown on the R4000 board (an R3000 Indigo shows a WD33C93A). Channel: descriptor pointer `+0x90`, control `+0x94`; start with
`0x90` (to memory) or `0x80` (to device); flush by setting bit 1 and polling bit 7 clear; bus reset by writing 1, 25 µs, 0
(established, chips HPC1 page). Interrupt local 0 bit 2, from the chip; the HPC1 raises none of its own for SCSI (established).
In swap mode the miniport asks ScsiPort for `MapBuffers`, copies through an uncached bounce extension and swaps words; on an
HPC1.5 it uses scatter/gather directly. Single channel; a second HPC in a GIO slot is not probed.

### 5.2 Ethernet

Later. NDIS miniport over the HPC1 ring (`+0x10`..`+0x5c`; reset by 7 then 4 to `+0x3c`, acknowledge by 6; established as the
IRIX driver's sequence) and Windy's Seeq layer at `+0x100`, lane 0. Which bit of word 0 the HPC clears on completion is unknown
(IRIX tests bit 31, NetBSD bit 30); the driver accepts either.

### 5.3 Keyboard and mouse

No 8042, so stock `i8042prt` is out. The keyboard is Z85C30 chip 0 channel A (`0x1fb80d08` control, `0x1fb80d0c` data, little-endian
lane 0), 600 baud, eight bits, odd parity; the mouse is channel B, 4800 baud (established, chips serial page from IRIX's driver
objects and the PROM). Bytes from the keyboard are one per event, bit 7 set on release; the host sends LED and bell state bytes;
a reset handshake sends `0x10` and expects `0xaa` (established for what IRIX does; other command bytes unknown). The mouse protocol
is in the chips serial page.

**A new port driver** in windo2's pattern (section 4.2 there): one driver, both channels, exporting the `kbdclass` and `mouclass`
connect IOCTLs, a translation table from SGI key numbers to XT set 1 codes, and its own `[Map.Keyboard]` and `[Map.Mouse]`
identifiers. Baud generator from the code's 3.672 MHz constant (software expectation; the pin is unknown). The table is the
largest unknown in this driver: IRIX's key numbering must be written out from public material (the X server keymap or a
NetBSD/OpenBSD `wskbd` table for the Indigo keyboard, not yet looked for).

Stock `serial.sys` takes the Zilog for a 16550 and crashes, so the install disables it (Windy notebook, observed).

### 5.4 Display

**The choice is open (owner question 2).** Neither board has a host-addressable linear frame buffer, so the miniport follows
Windy: a shadow frame in FirmwarePermanent RAM, aligned to 1 MiB (the Windy notebook's `MmMapVideoDisplay` finding), a refresher
pushing dirty bands, the display node a child of the multifunction adapter.

| Board | What the push needs | Emulator | Cost |
|---|---|---|---|
| LG1 (Entry, REX1, 8-bit, at `0x1f3f0000`) | REX1 host-pixel writes and a palette load | none (no REX1 model in iris or QEMU) | a new REX1 model and miniport; the chip is small |
| GR2 family (Elan, XS, XS24, XZ at `0x1f000000`) | HQ2 command FIFO, pixel transfers to RE3, XMAP5 and the Bt-series DAC for colour | iris models XZ and Extreme on the Indigo2 (`src/dev/gr2`) | the miniport only, once GR2 is wired to an IP20 machine; the HQ2 command interface must come from the gr2 reverse-engineering repository, not from iris's reference material |

Recommendation: **GR2 XZ first** for emulator cost, LG1 second for the cheapest real board. Mode 1024x768 at 8 bits on both
until a board's timing tables are read. Whether either board accepts a little-endian CPU's word stores unchanged is unknown
(risk 4); the first display test checks a known pixel word.

### 5.5 The configuration tree

Windy 5.6 with these changes. Root `SGI-IP20` (the PROM's identifier, established), processor `MIPS-R4000` with an FPU child,
three cache nodes including the type-7 secondary. SCSI adapter `WD33C93` with Memory `0x1fb80120` length 8 and `0x1fb80088`
length `0x20`, Interrupt 0/2. Network `ec0`, Memory `0x1fb80100` length `0x20` and `0x1fb80008` length `0x58`, Interrupt 0/3.
Keyboard and pointer controllers point at the serial port driver's ranges with Interrupt 0/5 and our identifiers. Display per
5.4. Serial controller for channel B of chip 1. Platform data adds HPC revision and swap mode.

## 6. Shared crates: what moves, what is new

Windy's `ip22hw` mixes chips both boards share with HPC3, IOC and Newport. Windigo should not copy it.

| Code | Today | After |
|---|---|---|
| `Backend`/`Hw`, recording backend, `mmio` asm | `ip22hw` | shared crate, with a per-device lane in `dev8` |
| MC, CPU-config EEPROM, cache classes, Count calibration arithmetic | `ip22hw` | shared |
| WD33C93 command layer, Seeq 8003 layer | `ip22hw`, lane 0 assumed | shared, lane from the port |
| HPC3 DMA, IOC, INT3, DS1386, Newport, REX3, VC2, XMAP9 | `ip22hw` | stay |
| HPC1 DMA and swap mode, INT2 at HPC1 offsets, DP8573A, NVRAM via the auxiliary byte, SGI keyboard translation, GR2 or LG1 push | none | `ip20hw`, new |
| HAL exports, IRQL tables, clock arithmetic | `hal-common` | unchanged |
| `devarc` builders, stub framework, hand-off block, boot-variable page, restart marker | `devarc` | shared; Indigo layer adds devices and hashes |

The split is one refactor of `ip22hw` that changes no Windy behaviour, landed before `ip20hw`; its name goes to the owner.

## 7. Memory and firmware

### 7.1 Memory against NT's needs

NT needs RAM at physical 0, a free block at 6 MiB (`osloader` is linked at `0x80600000`) and RAM below 512 MiB. The stock PROM
gives RAM from `0x08000000` only and a 512 KiB alias at 0 (established). Same answer as Windy: the stub writes a `MEMCFG` that
moves one bank to base 0. Whether the MC decodes a bank there is **unknown** (risk 1, the same chip as the Indy's, so one answer
serves both). Indigo specifics:

- **One bank is the common case.** Minimum and base fits are one or two banks of 16 MiB (one Usenet report), and the PROM's
  working area (`0x08740000`..`0x087fffff`) and stack sit in bank 0. Windy's single-bank path (remap and flip from code in the
  patched ROM, with its own stack) is mandatory here, not an edge case.
- NT 4.0 wants 16 MiB on MIPS (inferred from its release requirements, not checked); a one-bank 16 MiB Indigo moved to base 0
  gives exactly that. The default test machine is two 16 MiB banks plus one 64 MiB, so the moved bank is not the stub's.
- The memory list stops below 256 MiB (the HPC1 reach and the low window).
- The PROM's own descriptor list stops at 128 MiB (established); irrelevant once the layer builds the list.

### 7.2 Chain and hand-off

Windy section 7 applies with: the flip routine at `0xbfc01320` (4.0.5D) or `0xbfc01390` (4.0.5G), each found by image hash;
the 4.0.5D vector has no `FlushAllCaches` slot (4.0.5G added one, inferred), so the stub flushes by index operations itself
before the `MEMCFG` write; the layer writes CPUCTRL1 `0x3016` and the HPC1 endian register (on a 1.5) before any DMA; the two-disk
scheme (volume-header boot disk, MBR NT disk) is unchanged because the IP20 PROM reads the SGI label (established) and NT's
loaders read MBR disks.

## 8. Emulators

**Neither iris nor QEMU models an IP20.** iris has an IP22/IP24 machine; its bus notes an HPC1 window it does not emulate
(`src/ip22_bus.rs`). QEMU `sgi-origami` has no IP20, IP22 or IP24 machine at all. Other emulators were not checked.

What iris already has that an IP20 machine reuses: MC (`mc.rs`, including the EEPROM-driven byte-order restart from the Windy
spikes), WD33C93A, Seeq 8003, Z85C30, 8254, 93C56 EEPROM, GR2 (XZ, Extreme), the little-endian CPU work and the reset-path patch
loader option. Minimum new model work, in order:

1. **IP20 machine**: R4000SC and R4400SC modules with the clocks above, three banks, the IP20 address map, PROM 4.0.5D and 4.0.5G
   by hash. Test: the stock PROM reaches its menu and `hinv` lists the CPU, caches and memory.
2. **HPC1 PIO**: the window with each byte device at its lane, both byte orders; the board-revision word; the auxiliary byte and
   NVRAM EEPROM; INT2 and the 8254 at their HPC1 offsets with the IP20 wiring.
3. **HPC1 DMA**: SCSI and Ethernet channels with the HPC1 descriptor format, the endian register as a selectable HPC1 or HPC1.5
   (an approximation either way until risk 2 is settled), and MC CPUCTRL1 `hpc_fx`/`hpc_little` steering the byte order, so a
   mis-set bit fails a test.
4. **DP8573A** clock.
5. **Keyboard and mouse** on Z85C30 chip 0 with the SGI protocol and host input.
6. **Graphics**: GR2 on the GIO32 graphics slot of the IP20 machine; REX1 for LG1 later.
7. **DSP audio stub** answering the PROM's start-up handshake (SRAM word 0 becomes 1 or 2), or the PROM reports no audio (a message,
   not a failure).

The project rule is that new device models land in QEMU first, with qtests, then move to iris. The Windy precedent was iris first,
because iris already ran the Indy. For the Indigo, QEMU would need every item above plus the MC, WD33C93, Seeq, Z85C30 and GR2
models it lacks; iris needs items 1 to 7. Owner question 1.

## 9. Milestones and acceptance tests

Rules as Windy 9: nothing is done on a build alone; a guest test's wall-clock cap is three times its first measured run.

| # | Name | Content | Acceptance on the emulator |
|---|---|---|---|
| 0 | Machine | emulator items 1 to 4 | stock 4.0.5D and 4.0.5G PROMs reach the menu; `hinv -t -v` captured into a durable note; the PROM's NVRAM, RTC and SCSI tests pass; IRIX 5.3 or 6.5 for IP20 boots to multi-user from disk as a model check |
| 1 | Shared-crate split | refactor of `ip22hw`; `ip20hw` host tests (lanes, HPC1 chain with end-of-chain, swap mode, INT2 tables, DP8573A) | Windy's host tests unchanged and passing; Windy's milestone 5 run still reaches Win32; `ip20hw` host tests pass |
| 2 | Hand-off and loader | stub, patch for both images, Indigo layer with a RAM disk | serial log shows `Config.BE = 0`, store and load at `0` and `0x600000`, `osloader` makes 13 of 13 ARC calls and enters the kernel; the same with one 16 MiB bank |
| 3 | Banner | HAL phase 0 | one banner line with board revision, MC and HPC revisions, swap mode, CPU part and Count rate within 1 percent, on serial B |
| 4 | Clock and interrupts | clock ISR, two demultiplexers | boot reaches bug check `0x7B`; 100 ticks per RTC second within 1; sources raised by a monitor command arrive at the vectors of 4.2 |
| 5 | Disk | miniport, HPC1.5 and swap modes | NT boots from disk to the display-missing STOP in both modes; a page-straddling read compares with the RAM-disk copy; a mis-set `hpc_little` fails |
| 6 | Text setup | display miniport, keyboard port driver, patched CD | hardware summary lists our computer, display, keyboard and pointer; a scripted key passes the licence; setup copies and restarts through `WR_ST` |
| 7 | Installed boot | boot variables in the permanent page | GUI setup's first window matches a golden crop hash |
| 8 | Desktop | mouse, 8 bpp, shutdown, restart | logon reached with a scripted Ctrl+Alt+Delete; a click lands; Restart returns through the layer |

**Later**: Ethernet, serial driver, LG1 (if GR2 went first), R4400 at 150 MHz, more than 256 MiB.

## 10. Risks and unknowns

| # | Item | Rating | Effect | What settles it |
|---|---|---|---|---|
| 1 | MC decode of a bank at base 0 | unknown | no RAM at 6 MiB | a store and load at `0x600000` on any IP20, IP22 or IP24 (no board held) |
| 2 | HPC1 or HPC1.5 on shipped Indigos; whether a plain HPC1 has the endian register | unknown (one log says HPC1) | swap mode is the only path | a read of `+0xc0` bits 7:6 on a board |
| 3 | What `hpc_little` does with an HPC1, payload and descriptors | inferred (payload), unknown (descriptors) | disk data or chain fetch wrong | hardware, or a second MC document |
| 4 | LG1 and GR2 under a little-endian CPU | unknown | no display | hardware; a model is no evidence |
| 5 | Free space in the IP20 images for the hook | unknown | the patch moves to a different site | read the 4.0.5D and 4.0.5G images |
| 6 | R4000 revision 2.2 errata beyond the TLB refill the NT kernel already handles | unknown | random faults on early modules | target revision 3.0 and the R4400 first |
| 7 | SGI keyboard key numbers and non-reset commands | unknown | no keyboard map | a public keymap table |
| 8 | Hand-off on hardware: EEPROM write, `WR_ST` and `MEMCFG`, the MC re-reading `LITTLE` | unknown | emulator-only path | hardware |
| 9 | Secondary line size and primary line strapping on the Indigo modules | unknown | wrong cache sweep | read Config on a board or a module capture |
| 10 | No IP20 emulator | observed | every milestone after 1 waits | emulator milestone 0 |

## 11. Sources and exposure

The [plan](../plan.md), the [Windy design](windy-nt-platform.md) and notebook, [windo2](windo2-nt-platform.md) section 4.2,
[the NT requirements note](../research/nt4-mips-requirements.md), [the IP22 feasibility note](../research/ip22-ip28-feasibility.md),
[arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md); chips `cf407188` pages listed at the top; iris `750ae7379` source tree listing,
`src/ip22_bus.rs` and `clanker/gr2/DESIGN.md`; QEMU `sgi-origami` `ef0dfe233d2` by `git grep`. The chips pages cite shipped IRIX
headers and objects and name some internal symbols; no such name is carried here except where a public driver uses it. No IRIX
source, restricted software store, leaked Windows source or Windows Research Kernel was opened. iris's GR2 notes say its
reference material includes decompiled IRIX graphics code; that material was not opened, and the GR2 miniport's facts must come
from the gr2 reverse-engineering repository.
