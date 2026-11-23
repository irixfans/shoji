# Windows NT 4.0 for MIPS on the SGI Indy, Indigo2 and Indigo2 IMPACT (IP22, IP24, IP26, IP28): feasibility

Status: research note, unreviewed. Nothing was built, booted or tested for
it. It reads published specifications, public driver sources, the iris
emulator's source and documents, and the shipped PROM images (static reading
only; no decompiled output is quoted). What the NT kernel needs is the
sibling studies' subject and is not repeated here.

Ratings: **established** (a published specification states it), **observed**
(a capture or a reading of a shipped binary or emulator shows it),
**software expectation** (a public driver or the shipped PROM assumes it),
**inferred** (follows from cited facts; nobody states it), **unknown**.

Machine names used: IP22 = Indigo2 (R4000/R4400); IP24 = Indy (R4000/R4400,
R4600, R5000); IP28 = Indigo2 IMPACT R10000; IP26 = POWER Indigo2 (R8000).
IP22 and IP24 share the chipset and are treated together ("IP22 family");
differences are called out.

## Verdict

| Machine | Verdict | One-line reason |
|---|---|---|
| IP22 Indigo2, IP24 Indy (R4x00, R4600, R5000) | **Plausible with named conditions** | The hardware was designed for either byte order, and the PROM contains the very routine that flips it. But the stock PROM flips the machine back to big-endian at every reset, so a little-endian hand-off needs a small patch to the PROM's reset path (or a little-endian PROM). The shim, ARC layer, HAL and drivers are new code. |
| IP28 Indigo2 IMPACT (R10000) | **Not plausible** (as specified) | All RAM sits at physical 512 MiB and above, out of reach of KSEG0/KSEG1, which a 32-bit NT kernel needs. The non-coherent R10000 store hazard applies to unmodified NT binaries on real hardware. The byte-order mechanism is unknown. Whether the memory controller could place RAM low is unknown and is the one thing that could change this. |
| IP26 POWER Indigo2 (R8000) | **Not plausible** | The ARC specification requires a system coprocessor compatible with the R3000 or R4000 (printed p. 30). The R8000 is "a radical microarchitectural departure ... a much larger TLB" (linux-mips list history post), and OpenBSD carries a separate TFP TLB handler (`sys/arch/mips64/mips64/tlb_tfp.S`) beside its R4000 one. iris has no IP26 model. Ruled out on those grounds (inferred); nothing further was studied. Its PROM is catalogued (070-1361, 6.0.1 Rev A) but was not read. |

"Original SGI PROM boots as normal, big-endian shim switches the CPU to
little-endian" works up to the switch and no further: the stock IP22/IP24
PROM undoes the switch in its first instructions after the restart
(section 1.4). The owner's fallback, "a port of SGI's own PROM", cannot be a
conversion of the shipped binary and the source is restricted (section 7).
The smallest departure that works is a patch of a few words in the PROM's
reset path, applied at load time to a user-supplied image.

There is no physical IP22, IP24 or IP28 in the project's hands (the owner's
SGIs are an Origin 350, an Octane2 and an O2), so every hardware claim below
rests on documents, public drivers, shipped PROMs and the iris model, not on
measurement.

## Hard blockers

| # | Blocker | Machines | Basis |
|---|---|---|---|
| B1 | The stock PROM reads Config.BE as its first act; if clear, it rewrites the CPU-config EEPROM back to big-endian and restarts the CPU. A little-endian CPU never gets past the PROM's reset path. | IP22 family | Section 1.4 |
| B2 | After the switch no PROM routine is callable (big-endian code). The shim needs its own console, timer and disk (or RAM-served files). It is an ARC-compatible first-stage firmware. | all | Section 7 |
| B3 | No stock NT driver or HAL exists for MC, HPC3, WD33C93A, Seeq 8003, IOC, INT2/INT3 or Newport; NT has no linear frame buffer to use on Newport. | all | Sections 2, 5 |
| B4 | RAM is not in KSEG0 on IP28 (all of it is at or above 0x20000000). On IP22 family, only low memory (256 MiB at 0x08000000) is in KSEG0. | IP28 (hard), IP22 (limit) | Section 2 |
| B5 | R10000 speculative stores corrupt DMA buffers on this non-coherent machine unless the compiler inserts cache barriers (Linux builds IP28 with `-mr10k-cache-barrier=store`). NT binaries have none. | IP28 | Section 4 |
| B6 | Where IP28's CPU gets its mode word, and whether software can change it, is not documented anywhere reached. | IP28 | Section 1.3 |
| B7 | iris has no little-endian CPU mode, no CPU-config EEPROM semantics (the EEPROM is modelled as a blank device whose content is never read back into the CPU), and no IP26. | all | Section 6 |

## 1. Byte order at reset

### 1.1 Where the mode bits come from

| Question | Answer | Rating |
|---|---|---|
| R4000/R4400 boot-mode source | A 256-bit serial stream on ModeIn, clocked out by ModeClock after VCCOk. Stream bit 2 (EndBIt) selects byte order: 0 little, 1 big. | established: R4000 UM ch. 9 (initialization sequence, Table 9-1) |
| Who supplies the stream on IP22 | A serial EEPROM on the CPU board. The MC sequences the three reset pins, reads three bits for itself, then lets the CPU read its 256 bits. The EEPROM's first bit is the MC's endian mode, the second the HPC GIO width, the third reserved; "the endian mode bit will be duplicated later in the EEROM for the processor". | established as design: MC Chip Specification sec. 2.9 and 5.6 (SGI-confidential banner; held in iris `docs/datasheets/indy/mc.pdf`) |
| The EEPROM is really there on shipped IP22/IP24 | The shipped PROMs bit-bang it through the MC register at 0x1fa00030 (read and write with the 93C56-style enable-write, write, disable-write sequence) and the iris authors report the PROM reading a cache-size word from it. | observed: PROM images below; iris `src/machine.rs` comment |
| Stream positions the PROM touches | One XOR with 0x8400 on word 0: bit 15 (first bit out, the MC's endian bit) and bit 10 (stream bit 5, which is R4000 mode bit 2 given the three leading MC bits). | observed: IP22 PROM 5.3 Rev E at 0xbfc01f00; IP24 PROM 5.3 Rev B10 at 0xbfc0a810; inferred that this matches the R4000 layout |
| R4600 and R5000 (Indy) | The same PROM routine flips the same mask on the same image family, which is evidence the module's EEPROM keeps the same word 0 layout. R5000 allows endianness from a BigEndian pin instead, "program mode ROM bit 8 to zero". The R4600 manual is not held. | inferred; R5000 pin: established (NEC VR5000 UM sec. 15.11); R4600: unknown |
| R10000 (IP28) | Mode word read from SysAD[63:0] at cold reset; endianness is word bit 15 and is copied into Config (also bit 15). Who drives SysAD on IP28 (the MC from some store) is not documented here, and the IP28 PROM has no EEPROM routine of the IP22 kind. | R10000 mechanism: established (`docs/datasheets/o2-r10000-module.md` citing the R10000 manual); IP28 source: **unknown** |

### 1.2 Can software change it

| Question | Answer | Rating |
|---|---|---|
| CPU side, directly | No. "Software cannot change the endianness of the System interface"; the boot-time order "remains fixed until the next time the processor mode bits are read". Status.RE (bit 25) reverses user mode only; kernel and supervisor mode keep the reset order. A little-endian NT kernel cannot be run on a big-endian CPU with RE. | established: R4000 UM sec. "System Interface Endianness" and Status RE description; R4000 UM instruction notation (ReverseEndian valid in User mode only); VR5000 UM sec. 15.11 |
| By rewriting the EEPROM | Yes on IP22 family. The MC exposes the EEPROM pins (CS bit 1, SCK bit 2, SO bit 3, SI bit 4 of the register at 0x1fa00030; reads at 0x1fa00034 in a big-endian CPU). "The processor can change the EEROM and then force a cold reset which will reload the CPU configuration bits." "The software will have to update both bits to change the endian mode." | established as design: MC spec sec. 2.9, 5.6; software expectation: the PROM does it |
| Restart without power cycling | CPUCTRL0 bit 16 (WR_ST) restarts the CPU and re-reads the EEPROM without resetting the rest of the machine; bit 19 (WRST) restarts without re-reading; bit 9 (SIN) resets the whole machine. DRAM refresh continues during WR_ST, so memory contents survive. The shipped PROM writes 0x10000 to MC offset 0 after changing the EEPROM. | WR_ST/WRST/SIN: established (MC spec sec. 5.1); the PROM's use: observed; that WR_ST re-reads the EEPROM: software expectation (the PROM relies on it) |
| Can a running big-endian program restart the CPU little-endian without reflashing | Yes, mechanically, on IP22 family: the shipped PROM's own routine, run backwards. The restart enters the PROM at 0xbfc00000, which is where it fails (1.4). | software expectation |
| Hardware risk of the EEPROM write | The write is the PROM's own sequence on a 93C56-style part; only word 0 is touched. A wrong value in the other words (clock divisors, cache sizes) could leave the CPU unable to start, so a shim must write exactly the PROM's XOR and nothing else. A wrongly little-endian EEPROM heals itself at the next reset because the stock PROM flips it back (1.4). Write endurance of the part is not documented here. | inferred; endurance unknown |

### 1.3 IP28

The IP28 PROM (6.2 Rev A, 070-1477-002, 1996-08-26) has no counterpart of the
IP22 reset-time check or the EEPROM routine: its reset vector jumps straight
into a 64-bit setup sequence (observed: reset at 0xbfc00004 jumps to
0xbfc003c8; no `xori 0x8400`, no references to MC offset 0x30/0x34 by the
usual address forms). That does not prove IP28 lacks a mode EEPROM; it shows
the PROM never changes it. The R10000 reads its mode word from SysAD, so some
board logic supplies a word including bit 15, and nothing reached says whether
that logic is software-writable. **Unknown.** This alone does not block (a
shim could in principle hold a hand-off in RAM, as in section 1.5) but there is
no evidence a switch is possible at all.

### 1.4 What the stock IP22/IP24 PROM does at reset (the blocker)

Observed in IP22 PROM 5.3 Rev E (070-1367-012, sha-256 `7b3eb338...b08b6cd8a`)
and IP24 PROM 5.3 Rev B10 (070-9101-011, sha-256 `333a0b2e...b86ae`), read
from the images iris embeds (hashes match `assets/prom-catalog.toml`):

1. The reset vector jumps to 0xbfc003c0 (both images).
2. It writes Config (K0 = uncached), reads it back and tests bit 15 (BE) at
   0xbfc003e8..0xbfc003ec.
3. If BE is **clear** (little-endian), it calls a routine (IP22 0xbfc01f00,
   IP24 0xbfc0a810) that reads EEPROM word 0, XORs 0x8400, writes it back,
   writes 0x10000 to MC offset 0 (WR_ST; the PROM uses the even word address,
   the little-endian view of CPUCTRL0), and returns into the same reset path.
4. That routine uses only word loads and stores, so it runs correctly on a
   little-endian CPU. Its evident intent is that the CPU restarts
   big-endian; nobody measured it (software expectation).

So the PROM already supports the machine being left little-endian by accident
and repairs it. For this project that means: **a big-endian shim can write the
EEPROM and restart the CPU little-endian, and the stock PROM will put it
straight back.** Memory is preserved across the restart, but the CPU never
leaves the PROM's reset path in little-endian mode.

Related evidence: a 1993 post by an SGI engineer (usenet-comp
`k0hsn04@zuni.esd.sgi.com`, "Re: NT and RISCos together?", 1993-08) says the
R4000 Indigo, Indigo2 and Indy "are all written to be pretty much endian
independent, but [the PROM] has to be compiled with different options. We did
actually build an endian independent prom as an experiment, but it was just
too difficult to maintain." The same thread repeats a rumour that the R4000
Indigo needs a new set of PROMs to run NT. Rating: **observed** (a first-hand
statement, no artifact). No such PROM is known to exist outside SGI.

A second hardware fact helps rather than hurts: the HPC3 boot-PROM interface
returns even PROM addresses as bits 31:16 and odd addresses as bits 15:0 of a
word, "so bits, not bytes, are read from the same location for a big or little
endian process" (HPC3 spec sec. 2.6.3.1). The PROM's instruction words
therefore read identically in either mode; only byte-level code and data
differ. **Established.**

### 1.5 The hand-off options

| Option | What it changes | Verdict |
|---|---|---|
| P0 stock PROM, unmodified | nothing | blocked by B1 |
| P1 a few words patched in the reset path: when the CPU is little-endian and a hand-off marker is present in RAM, jump to the marker instead of flipping. Applied at load time to a user-supplied PROM image (nothing from the image is committed) | the IP22/IP24 branch at the Config.BE test | smallest change that works; an altered shipped firmware, not a replacement. In iris a runtime patch is an approximation and must be labelled so. |
| P2 a little-endian build of the whole PROM | thousands of byte-level sites plus data | not available: see section 7 |
| P3 a new firmware | everything | the owner's stated last resort |

The shim must also survive the PROM skipping its own memory initialisation:
because WR_ST leaves the MC and DRAM running, RAM and MEMCFG are intact at the
hand-off point (MC spec WR_ST text). **Inferred** that nothing else in the
machine needs re-initialisation.

## 2. Memory map and reach of a 32-bit kernel

KSEG0 and KSEG1 each map physical 0 to 0x1fffffff (512 MiB), cached and
uncached; mapped segments reach the rest. **Established** (R4000 UM ch. 4).

| What | Physical address | KSEG1 / KSEG0 virtual | Reach | Source and rating |
|---|---|---|---|---|
| Low-memory alias | 0x00000000 - 0x0007ffff (512 KB, mirrors the first 512 KB of RAM) | 0xa0000000 / 0x80000000 | yes; carries the exception vectors | established: MC spec sec. 4 ("necessary for the CPU exception vectors"). On IP28 iris aliases it to 0x20000000 (derived from the PROM's use; observed in iris) |
| EISA I/O (Indigo2 only) | 0x00080000 (64 KB), alias 0x00090000 | 0xa0080000 | yes | established: MC spec sec. 4; Linux `ip22-setup.c` maps EISA I/O from 0x00080000 |
| EISA memory | 0x000a0000 - 0x07ffffff, and 0x80000000 - 0xffffffff | low part KSEG1; high part TLB only | partly | established: MC spec sec. 4 |
| Low local RAM | 0x08000000 - 0x17ffffff (256 MB max, banks 0-1) | KSEG0 0x88000000 | yes | established: MC spec sec. 4; Linux `mc.h` SEG0 0x08000000; iris |
| Reserved GIO | 0x18000000 - 0x1effffff | | bus error/timeout | established |
| Newport (REX3) | slot 0x1f000000 - 0x1f3fffff, registers at 0x1f0f0000 | 0xbf0f0000 | yes | established: MC spec sec. 4; iris `REX3_BASE` |
| GIO expansion 0 / 1 | 0x1f400000 (2 MB) / 0x1f600000 (4 MB); a second Newport answers at 0x1f4f0000 in iris | | yes | established; iris |
| MC registers | 0x1fa00000 | 0xbfa00000 | yes | established |
| HPC3 chip 0 / chip 1 | 0x1fb80000 / 0x1fb00000 | | yes | software expectation: Linux `hpc3.h` |
| WD33C93A SCSI 0 / 1 external registers | 0x1fbc4000 / 0x1fbcc000 | | yes | established: HPC3 spec; Linux `hpc3.h` layout |
| Seeq 8003 Ethernet external registers | 0x1fbd4000 | | yes | same |
| HPC3 PBUS PIO channels | 0x1fbd8000 + 0x400 x channel | | yes | same |
| INT2 (Indigo2) | PBUS channel 4, 0x1fbd9000 | | yes | software expectation: Linux `ip22-hpc.c`; iris |
| IOC (both): parallel port, two Z85C30 channels, keyboard/mouse (8042-compatible), INT3 on Indy | PBUS channel 6, 0x1fbd9800: serial 0x30/0x34/0x38/0x3c, keyboard/mouse data 0x40 command 0x44, INT3 from 0x80, 8254 timer counters from 0xb0 | | yes | software expectation: Linux `ioc.h` / `ip22-hpc.c`; offsets as used by iris `src/dev/ioc.rs` |
| Real-time clock / NVRAM | 0x1fbe0000 (14 registers) then battery RAM (Dallas part; Indy DS1386 per iris, Indigo2 per Linux `ds1286`) | | yes | software expectation: Linux `hpc3.h`; iris |
| Boot PROM | 0x1fc00000 (4 MB window; 512 KB image) | 0xbfc00000 | yes | established |
| High local RAM | 0x20000000 - 0x2fffffff (MC window: 128 MB populated on IP22 family per Linux, 512 MB on IP28) | not in KSEG0/KSEG1 | **no** (TLB/xkphys only) | established (address); Linux `mc.h` for sizes |

Reach conclusions:

- Every device sits below 512 MiB, so a 32-bit HAL reaches all of it through
  KSEG1. **Established** (segment sizes, addresses). The two exceptions are
  EISA memory above 2 GiB and RAM above 512 MiB, which need mapped pages.
- IP22/IP24: RAM that KSEG0 can map is the low 256 MiB at 0x08000000
  (KSEG0 0x88000000) plus the 512 KB alias at 0x80000000. So physical RAM does
  not start at 0. Whether NT's loader and memory manager accept a RAM base of
  0x08000000 with a 512 KB alias at 0 is the kernel sibling's question; this
  study only supplies the layout. High-bank RAM is unusable to a KSEG0-only
  kernel.
- IP28: the memory map in iris, taken from the shipped PROM's behaviour, has no
  RAM below 0x20000000 (`ip28_has_no_lomem`, `src/memory_map.rs` test). Linux
  loads IP28 kernels at 0xa800000020004000 in xkphys with the note "what IP22
  does at 128MB+ in ksegN, IP28 does at 512MB+ in xkphys" (`Platform`).
  Rating: **observed** (iris, Linux). The IP28 MEMCFG base shift is 24 bits
  (16 MB granule) against 22 on IP22 (Linux `ip22-mc.c`), so the register can
  in principle name a bank below 512 MiB; whether the MC will decode one there
  is **unknown**. If it did, an IP28 shim could place bank 0 at 0x08000000
  (see experiment E5).
- The exception vectors at physical 0 and ARCS's structures (system parameter
  block at 0x1000, firmware vector at 0x1800, per iris `ip22_bus.rs`) sit in
  the low alias, so an NT-style ARC layer at 0x80001000 is natural on
  IP22. Observed on iris; the standard ARC location is in the siblings.

## 3. Device byte order from a little-endian CPU

The chips were designed bi-endian. Everything below is **established** from the
three specifications unless marked otherwise.

| Block | Behaviour with a little-endian CPU | Hardware help |
|---|---|---|
| MC registers | 32 bits wide on SysAD[31:0]. "All of the MC registers will respond to two different addresses": odd words (offsets 4, 0xc) for a big-endian CPU, even words (0, 8) for a little-endian one. The MC CPUCTRL0 LITTLE bit "if this bit does not match the endian mode of the R4000 the machine will not work". | Dual address decode; LITTLE bit set from the EEPROM |
| HPC3 PIO | Registers are 32-bit words; external devices are 8 or 16 bits wide in bits 7:0 or 15:0. "Byte/halfword oriented code will be endian-sensitive! Word oriented code will not be." CPU endianness comes from the endian bit in the GIO64 byte-count cycle, "so processor loads and stores can be of either endian". In a little-endian CPU a byte register is read at the word's byte 0, not byte 3. | Hardware conveys the endian |
| HPC3 DMA | Per-channel endian bit (SCSI control bit 1, Ethernet RX/TX control bit 8, PBUS control bit 1) and a global bit for descriptor fetches (GIO_MISC bit 1); per-channel byte-swap bits for PIO and DMA (`HPC3_SPCFG_SWAP`, `HPC3_SDCFG_SWAP`). | Software never swaps DMA data |
| MC fixed-endian bits | CPUCTRL1 HPC_FX/EXP0_FX/EXP1_FX force a device's DMA order; "needs to be asserted for HPC1.5 and deasserted for HPC3". | n/a for HPC3 |
| IOC / INT2 / INT3 / Z85C30 / 8042 / 8254 | 8-bit registers on 32-bit boundaries (Linux struct layout puts the byte at +3 for a big-endian CPU; a little-endian CPU uses +0). Word access is wrong ("bad things happen", Linux `ioc.h`). | none needed |
| Newport REX3 | "supports both little-endian and big-endian addressing conventions in GIO64 mode"; "bi-endian support" in the feature list. SWAPENDIAN in HOSTRW/DCBDATA is a pixel-storage option, unrelated. | in hardware |
| EISA (Indigo2) | The bus is little-endian; the MC takes the CPU endian. No spec text reached describes byte-lane handling for a little-endian CPU. | inferred that it is natural |

The same register set therefore works for either order, which is consistent
with the SGI post in 1.4. Open: whether anything in the Indigo2 path (the
second HPC, EXTIO bits at 0x1fbd9900 with 16-bit reads, EISA) has an
undocumented big-endian assumption. **Unknown.**

## 4. Interrupts, timers, DMA, caches, and the R10000 hazard

| Topic | Finding | Rating |
|---|---|---|
| Interrupt delivery | INT2/INT3's six lines go to the MC, not the CPU; "the MC chip will generate writes to the processor when the interrupt lines change", setting Cause bits. Software sees ordinary Cause.IP/Status.IM. | established (MC spec sec. 2.8) |
| CPU line map | IP2 = local 0 (GIO FIFO, SCSI 0/1, Ethernet, MC DMA, parallel, GIO1, mappable 0), IP3 = local 1 (panel, mappable 1, HPC DMA, AC fail, VINO, GIO2/retrace), IP4/IP5 = the two 8254 timers, IP6 = bus error, IP7 = Count/Compare. EISA, keyboard, serial and GIO slots arrive as "mapped" interrupts through local 0/1. | software expectation: Linux `ip22.h` |
| System clock | Linux does not use the 8254 as an interrupt source ("as an interrupt driving timer it does not [work] because of bug") and drives the tick from CP0 Count/Compare, calibrating Count against the 1 MHz 8254 counter 2. An NT HAL for these machines should do the same. | observed (Linux `ip22-time.c` comment) |
| DMA descriptors | HPC3 descriptors are three words (buffer, count/flags, next) in main memory, endian per the GIO_MISC bit. SCSI uses WD33C93A with HPC3 channels; the HAL needs a miniport (B3). | software expectation: Linux `hpc3.h` |
| Cache coherency of DMA | The MC issues no snoop to the CPU, "no other caches to update or invalidate"; only graphics DMA has a snoop enable (CPUCTRL0 SNOOP_EN). So the HAL must write back and invalidate around HPC3 DMA. | established (MC spec sec. 3.1.3, 3.3, 5.1) |
| Cache geometry | R4000/R4400 primary caches are direct-mapped (8 or 16 KB per side) with an optional board secondary cache on SC parts; R5000 primary caches are 32 KB two-way (VR5000 UM); R4600 not held. NT's cache routines assume the R4000 organisation, so R5000 and R4600 parts need checking in the HAL; Indy's secondary cache is board-level (Linux carries `sc-ip22.c`, not read in detail). | R5000 geometry: established; R4600 and Indy secondary cache: unknown for NT |
| R10000 hazard (IP28) | Linux builds the IP28 kernel with `-mr10k-cache-barrier=store`, and names "SGI IP28 Indigo2 rsp. SGI IP32 aka O2" as the non-I/O-coherent R10000 systems where the CPU "can speculatively fill random cachelines with stale data at any time", requiring a flush after DMA. NT's MIPS binaries have no such barriers. The IP28 PROM also runs memory uncached and Linux's `prom_cleanup` leaves a "slow mode" after ARCS is done. | established for the hazard (Linux comment); observed for the Linux mitigation; consequence for NT binaries: inferred |
| Hazard in iris | iris's R10000 is "functional emulation, not a timing or out-of-order CPU model", so the hazard cannot appear there. An iris IP28 run proves nothing about the real machine. | observed (`docs/indigo2-ip28.md`) |
| Mitigations on real hardware | Uncached KSEG0 for the whole kernel (very slow), or rebuilding NT with barriers (impossible for shipped binaries). Either changes the project's premise. | inferred |

## 5. Boot display on Newport

The chipset is REX3 plus VC2, XMAP9, CMAP and a RAMDAC. There is no linear
frame buffer a CPU can write; pixels go in through REX3 commands (a block fill,
a host-data write that streams pixels at the current iterator position, a
screen-to-screen copy). Linux's Newport console shows the working shape:
`newport_con.c` programs DRAWMODE0 for a block draw with a stipple/ZPATTERN
write per glyph row, uses a colour-index pixel mode, a colour map at 0..15, and
resets VC2 and XMAP only for its own use. **Software expectation.**

| Need | Finding | Rating |
|---|---|---|
| Can the shim write boot text | Yes, if Newport is initialised. iris notes the PROM "often delays or skips graphics initialisation on Indigo2-class hardware" (`docs/indigo2-ip22.md`), so on an Indigo2 the shim may have to bring VC2/XMAP up itself; on an Indy the PROM's 1280 x 1024 8-bit colour-index text console is the expected starting state (inferred). Fill the background with a REX3 block draw, draw each 8 x 16 glyph row with a host-data or stipple write. A serial console on the IOC's Z85C30 is far simpler and is the sensible first path. | software expectation; the "PROM leaves the video mode" part is inferred |
| ARC display functions | NT's loader expects console output through the firmware's `Write` plus cursor/colour handled through `GetDisplayStatus` and ANSI-like sequences. | established: ARC specification 1.2 (printed p. 92 for `GetDisplayStatus`) |
| Kernel video miniport | A standard NT miniport plus the stock framebuffer or VGA-compatible driver wants a linear frame buffer. Newport has none. Options: a miniport that holds a shadow buffer in RAM and flushes dirty rectangles to REX3 host-data writes (slow, workable), or a full display driver issuing REX3 commands (large). | inferred |
| IP22 graphics other than Newport | GR2 (XZ/Extreme) and IMPACT (MGRAS) are separate command interpreters with no public programming documentation reached. iris implements them from our reverse-engineering repositories; NT would need new drivers for each. | observed (iris `docs/indigo2-ip22.md`); NT driver: unknown |
| IP28 | IMPACT only; "IP28's IRIX kernel has no Newport driver". No linear frame buffer, no public documentation. | observed (iris `docs/indigo2-ip28.md`) |

## 6. Emulator side: iris

Checkout read: iris at commit `9341cf0d8`, read only.

### 6.1 What iris models today

| Item | State | Evidence |
|---|---|---|
| Machines | IP24 Indy, IP22 Indigo2 (R4400 or R5000), IP28 (R10000); IP26 not present. One binary; profile selects the machine. | `docs/indigo2-ip22.md`, `docs/indigo2-ip28.md`, `README.md` |
| PROMs | Built-in IP22 5.3 Rev E, IP24 5.3 Rev B10, IP28 6.2 Rev A; an external file may replace them. | `src/dev/embedded_prom.rs`, `data/proms/proms.toml` |
| Memory map | Low alias, lomem 0x08000000 (256 MB window), himem 0x20000000; IP28 has himem only and its alias points at 0x20000000. MEMCFG writes move banks. | `src/ip22_bus.rs`, `src/memory_map.rs` |
| MC | Registers incl. MEMCFG, CPUCTRL0 (SIN, WR_ST and WRST requested as a CPU reset), SYSID, the CPU-config EEPROM at 0x1fa00030 as a 93C56 whose power-up state is erased (0xFFFF); only the cache-size word is ever written. The EEPROM's endian bits and WR_ST re-read do nothing. It accepts either word address of a register (`offset & !4`). | `src/dev/mc.rs` |
| HPC3 | SCSI/Ethernet/PBUS DMA channels honour a per-channel endian flag by byte-swapping words; the GIO_MISC register is stored, its descriptor-endian bit is not visibly used. | `src/dev/hpc3.rs` (lines near `swap_bytes`; `gio_misc`) |
| CPU | R4400, R5000, R10000; interpreter plus a JIT. Config resets to 0x8000 (big-endian). `STATUS_RE` is named in the register definitions and monitor display but no load/store reads it. | `src/cpu/mips_core.rs` |
| Data path | "Word-transparent": memory holds host words; bytes and halfwords are packed and unpacked in the CPU with shifts, on a big-endian lane convention; the bus sees aligned words and doublewords with byte enables. | `HACKING.md` sec. 2; `src/dev/mem.rs` |
| Devices | WD33C93A, Seeq 8003, Z85C30, IOC/INT2/INT3, 8042, DS1386, HAL2, Newport REX3, VINO; GR2 and IMPACT. | `src/dev/` |

### 6.2 What a little-endian guest needs

| Piece | Work | Notes |
|---|---|---|
| CPU endian state | A per-CPU `BigEndianMem` read from reset configuration and visible in Config bit 15. Kernel/supervisor use it; user mode XORs with Status.RE. | R4000 UM semantics |
| Load/store lanes | Mirror the sub-word index (byte `a ^ 3`, halfword `a ^ 2`), reverse LWL/LWR/SWL/SWR and the 64-bit LDL/LDR/SDL/SDR, swap the two halves of 64-bit accesses (LD, SD, LDC1, SDC1, and the MIPS III 64-bit atomics). Word accesses need nothing because memory holds word values. | `exec_lb`/`exec_sb`/`exec_lwl`/`exec_ld`/`exec_ldc1` and kin in `src/cpu/mips_exec.rs` (about 30 handlers) plus the matching emission sites in `src/cpu/jitv2/codegen.rs` and `analyzer.rs` |
| Instruction fetch | Unchanged: the PROM's words read the same either way (1.4). | established design |
| Device lanes | Device models already receive big-endian lane addresses (the byte register at word offset +3). The CPU's lane mirror makes a little-endian byte access at +0 arrive at +3 with no change to devices. | inferred from the HPC3 text and iris's lane convention |
| MC reset path | Source CPU Config.BE at reset from EEPROM word 0 (bit 10, with bit 15 for the MC), re-read on WR_ST, keep it across WRST; the MC LITTLE bit (bit 18 in the specification and in the PROM's code) follows. | spec and PROM agree on bit 18; Linux's header names bit 17 LENDIAN and bit 18 a warm-reset flag, a discrepancy to settle before coding |
| DMA | Honour the channel endian bits (present) and the descriptor-endian bit (not present). | `src/dev/hpc3.rs` |
| Snapshots, GDB stub, monitor | Carry the mode. | not examined |
| PROM patch (P1) | A load-time patch of the reset branch, marked as an approximation (`docs/agents.md`: an approximation requires stated limitation, evidence, a discriminating test and independent review). | project rules |

Cost sits in the CPU core's sub-word paths, not in the machine model; the MC
and HPC3 already carry the hooks.

## 7. The PROM

### 7.1 What the shim relies on

| PROM duty | Evidence |
|---|---|
| Reset path, endian repair (1.4) | observed, IP22 and IP24 |
| MC and DRAM initialisation (MEMCFG, sizing, test, ECC on IP28), HPC3, IOC, INT2/INT3 setup, SCSI bus scan, Newport/VC2/XMAP initialisation, console text | software expectation (what iris must reproduce to run the same PROM; `docs/datasheets/ip22-boot-chime.md` header lists PROM duties, but its author was exposed to restricted source and its content is not used here beyond the part numbers) |
| ARCS: system parameter block at physical 0x1000, firmware vector at 0x1800, configuration tree, memory descriptors, environment (variables kept in the HPC3-side 93CS56), file open/read for disks, console write | observed in iris notes (`src/ip22_bus.rs` alias comment); PROM strings for the loader |
| Standalone program loading: volume-header `sash` ("sashARCS" on IP22/IP24, "sash64" on IP28 per PROM strings; `bootp()sashIP22` for network), ELF only; "WARNING: file loaded but not executed: opposite endian" when the file's byte order disagrees | observed: strings in all three images |
| Leaves caches initialised, the MC in a defined state, memory sized and cleared | inferred |

A big-endian ELF shim (IP22/IP24: 32-bit "sashARCS"-style program; IP28: 64-bit)
can use the PROM's ARCS for everything before the switch, including reading
osloader, kernel and HAL from disk into RAM (WR_ST preserves RAM, 1.5). After
the switch the shim is the firmware: ARC vector, console, memory descriptors,
time, a file service backed by what it preloaded (or a minimal SCSI driver),
configuration tree. That is new code but small relative to a PROM. ARC mandates
little-endian multibyte data (ARC specification 1.2, printed p. 30).

### 7.2 What a little-endian PROM port involves

| Fact | Value |
|---|---|
| Image size | 512 KB (all three PROMs) |
| Byte and halfword memory instructions in a linear scan of the IP22 image | lb 889, lbu 1985, lh 451, lhu 399, sb 1664, sh 490; unaligned lwl/lwr/swl/swr 3154; ldl/ldr/sdl/sdr 1710. Counts include data that decodes as code; read them as an upper bound, not a count of sites. |
| Same on IP28 | lb 699, lbu 1789, lh 420, lhu 224, sb 1449, sh 374; lwl/lwr/swl/swr 150; ldl/ldr/sdl/sdr 1488; 64-bit ld/sd about 19,700 |
| Dense data | strings and tables are byte-ordered; per-32 KB entropy of the IP22 image is 5.6 to 6.0 bits per byte across most of it (3.0 in the last block), so there is no clean code/data split to swap |

Consequences (rating: **inferred** from the counts and the 1993 post):

- A little-endian PROM is a rebuild from source with different compiler
  options. SGI did it once as an experiment and abandoned it. The only source
  is restricted vendor source, which implementers may not read; the
  clean-room rule rules this path out, not difficulty.
- Converting the shipped binary is not mechanical: thousands of sub-word and
  unaligned sites and byte-ordered data. This is the same conclusion the O2
  sibling reached for its PROM.
- A port of the *reset path only* (P1) is a handful of words and keeps SGI's
  PROM doing everything else. This is what the verdict assumes.

## 8. Smallest experiments (emulator only; no guests launched for this note)

| # | Question | Machine | Smallest experiment | Settles |
|---|---|---|---|---|
| E1 | Does the stock PROM flip a little-endian CPU back, as read? | IP22, IP24 | In iris, give the MC's CPU-config EEPROM word 0 a little-endian value, make CPU reset report Config.BE = 0 from it, keep big-endian lane semantics (the PROM routine uses only word accesses), boot the stock PROM. Expect: the flip routine runs, EEPROM word 0 is XORed with 0x8400, CPUCTRL0 receives 0x10000, the CPU restarts big-endian. | B1, section 1.4 |
| E2 | Does a big-endian program restart the CPU little-endian? | IP22, IP24 | Same model; add the re-read on WR_ST. A hand-built big-endian test image written to the volume header performs the EEPROM write and WR_ST; trace shows Config.BE = 0 after restart. | section 1.2 |
| E3 | Little-endian CPU core | IP22, IP24 | Lane mirror in the interpreter only (JIT off). A hand-assembled little-endian image, run from RAM by a P1-patched PROM, prints a line on the IOC's Z85C30 and reads a WD33C93A status register at word offset +0. | section 3, 6.2 |
| E4 | End-to-end hand-off | IP22, IP24 | Shim (big-endian ELF) preloads a blob through the PROM's ARCS, writes the EEPROM, issues WR_ST; the P1 patch jumps to the blob in little-endian; a stub prints over serial. Compare with and without the patch. | B1, B2, sections 1.5, 7.1 |
| E5 | Can RAM sit below 512 MiB on IP28 | IP28 | A big-endian 64-bit test under the IP28 PROM rewrites MEMCFG0 to put bank 0 at 0x08000000 and reads/writes it through KSEG0. In iris this only tests the model; the hardware answer needs an MC-revision document or an IP28 trace and **cannot be settled without one**. | B4, section 2 |
| E6 | IP28 mode source | IP28 | None in the emulator: iris hardwires it. Needs a board document. | B6 |

E1 needs only an EEPROM-to-Config hook and no little-endian instruction
semantics, so it is the first step and costs the least.

## 9. Unknowns

- IP28: where the R10000 mode word comes from and whether software can change
  it; whether the MC will decode RAM below 512 MiB; the real effect of the
  "slow mode" left by the PROM.
- R4600 mode-bit layout (manual not held); whether Indy R5000 modules take
  endianness from the EEPROM or the BigEndian pin.
- Whether the IP22/IP24 PROM chips are mask, EPROM or flash parts (the HPC3
  spec provides a write-enable "for future use of a FLASH PROM"). This decides
  whether P1 could ever be applied to a real machine.
- Whether anything on the Indigo2 side (EXTIO, second HPC, EISA) assumes
  big-endian.
- EEPROM write endurance and the non-endian words' sensitivity.
- CPUCTRL0 bit position of the endian flag: the MC specification and the
  PROM's code agree on bit 18; Linux's header says bit 17. Settle before
  modelling.
- NT-side matters (kernel placement with RAM at 0x08000000, R4600/R5000
  support, cache routines) belong to the sibling studies.

## 10. Sources and exposure

- MC Chip Specification, HPC3 Chip Specification and REX3 Specification: SGI
  documents with a confidentiality banner, held in iris
  `docs/datasheets/indy/` (`mc.pdf`, `hpc3.pdf`, `rex3.pdf`). Read as published
  manuals under the project rule for banner-marked published SGI manuals;
  whether these three are inside the Library's cleared set was not confirmed.
- R4000 User's Manual (`R4000_um2.pdf`) and NEC VR5000 User's Manual, iris
  `docs/datasheets/cpu/`; ARC Specification 1.2, Library
  `launcher-docs:library/cache/arc/arc-specification-1.2.pdf`.
- Linux: `arch/mips/sgi-ip22/` (`ip22-mc.c`, `ip22-hpc.c`, `ip22-time.c`,
  `ip22-setup.c`, `ip22-eisa.c`, `ip28-berr.c`, `Platform`), `asm/sgi/{mc,hpc3,ioc,pi1,ip22}.h`,
  `arch/mips/mm/dma-noncoherent.c`, `drivers/video/console/newport_con.c`.
  OpenBSD sgi: `distrib/notes/sgi/hardware`, `sys/arch/mips64/mips64/tlb_tfp.S`.
  Library mail: usenet-comp `k0hsn04@zuni.esd.sgi.com`; linux-mips list R8000
  history post.
- PROM images: IP22 070-1367-012 (5.3 Rev E), IP24 070-9101-011 (5.3 Rev B10),
  IP28 070-1477-002 (6.2 Rev A, 1996-08-26), taken from iris `data/proms/`
  (hashes equal `assets/prom-catalog.toml`). Read with a MIPS disassembler on a
  linear scan; addresses above are image addresses.
- iris at `9341cf0d8`.
- Exposure: no restricted vendor-source result was opened. A search for R10000
  documents returned two IRIX vendor-source hits, listed by path only and not
  read. `docs/datasheets/ip22-boot-chime.md` was opened for its header; its
  author read restricted source, and nothing from it other than the PROM part
  numbers (also in the catalogue) is used.
