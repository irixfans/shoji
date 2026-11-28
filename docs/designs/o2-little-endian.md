# A little-endian CPU on the O2 model: design

Status: design, not implemented. An independent review of the first draft
([review](../research/review-o2-little-endian.md)) confirmed the
adopted rule and the claim that no device or region changes; this revision
addresses its findings. It turns the
[little-endian spike](../research/spike-o2-little-endian-qemu.md)
and the [feasibility note](../research/o2-feasibility.md) into a
plan for QEMU's `o2` machine, for the Windows NT 4.0 platform layer described in
[windo2](windo2-nt-platform.md). No code is landed by this note. Property and
setting names below are placeholders until the owner names them.

Ratings follow QEMU's SGI manual pages (`docs/devel/sgi-manual-pages.rst` in the
QEMU repository): **established** (a published specification states it),
**observed** (a capture, a shipped binary or a command run shows it),
**software expectation** (a public driver or manual page assumes it),
**inferred** (follows from cited facts, nobody states it), **approximation** (the
model's choice, with a stated limit) and **unknown**.

## Summary

1. **The hardware gives almost no byte-order control to model.** CRIME has one
   read-only status bit (control register bit 8) and a reset-time input; MACE
   and GBE have none. Everything behind CRIME is big-endian by wiring. The CRIME
   specification's only statements about little-endian operation are a pin
   description, that status bit and a revision-history item reading "Remove
   Support for Little Endian". Bridge, the chip the owner pointed to as the
   pattern, is the opposite: a system endian bit, per-device swap bits and a full
   set of little-endian tables. The O2 chips document none of that, so what a
   little-endian CPU sees on the processor side of CRIME is **unknown**
   (section 1).
2. **The CPU's byte order is a reset strap.** The model stands in for a
   reprogrammed mode PROM with one catalogue setting that targets the CPU's own
   `big-endian` property, the way the `ec` and `ep` settings target the R5000's
   inputs. `o2.c` reads the property instead of forcing it, and hands it to CRIME
   (section 2).
3. **Adopted rule (an approximation, section 3).** Every CRIME, MACE and GBE client
   and every DMA agent stays exactly as it is. A little-endian CPU reaches the same
   bytes at the same addresses as a big-endian CPU and reads them with its own
   byte order, so an access of *n* bytes returns the byte reversal of what a
   big-endian CPU gets. QEMU's memory core already does this for the regions'
   big-endian declarations. It invents no device behaviour. Its visible cost is
   that a 64-bit register read as a doubleword and a 32-bit register read as a
   word come back byte-swapped, which the NT platform layer must undo.
4. **No device, region table or `mace*.c`, `gbe.c`, Ethernet or flash model
   changes.** The production change is one CRIME property with a status bit and a
   migration guard, and two small hunks in `o2.c`, plus one catalogue setting
   (section 3.6).
5. **Handoff.** The O2 model session owns `o2.c` and `crime.c` on its integration
   branch and implements this there; nothing is built as a separate series on
   top (section 7).
6. **Hardware.** No read-only check on the owner's big-endian R5000 O2 can show
   little-endian behaviour. Only a module strapped little-endian can. None is
   proposed without the owner's agreement (section 8).

## 1. What the hardware documents

Specifications read: CRIME 1.5 rev 0.3, MACE 2.0, GBE 1.1 and Bridge rev 4.0, from
the Library cache (`docs/library/cache/sgi-hw/o2-CRIME-spec.pdf`,
`o2-MACE-spec.pdf`, `o2-GBE-spec.pdf`; `docs/library/cache/asic/sgi-bridge-asic-spec-rev4.0.pdf`).
CRIME and MACE page numbers are PDF pages. Bridge pages are printed pages; its
Appendix A tables were read from page images because the text layer is poor.
I searched each O2 specification for "endian", "swap", "lane", "byte mask" and
"partial" and read only the pages cited. The MACE and GBE files embed vendor
hardware description and sample driver code; I did not read either. Two keyword
hits happened to print a few lines of sample C (a CRC routine and UART constants);
none is used here.

### 1.1 CRIME

| Fact | Where | Rating |
|---|---|---|
| CPU interface control register bit 8, "Endianness", read-only, reset value "NA": 0 little-endian, 1 big-endian. The other defined fields are the cold reset (bit 11), the soft reset (bit 10, not used in 1.5), the watchdog enable (bit 9), the speculative-load limit (7:5) and bits 13:12 (R5000 SysADC check bits, not used in 1.5); none swaps anything | PDF p. 114-115, Table 5-9 | established that the bit exists; that it follows the CPU's protocol input: inferred |
| Pin `Big_Endian`, input: 1 means the CRIME/CPU protocol is big-endian, 0 little-endian. The note says CRIME 1.5 gets the information from the R10000 mode stream and the pin "could be eliminated" | p. 29 | established; whether any board wires it: unknown |
| R10000 mode bit 15, "MemEnd", default 1, big-endian. CRIME reads the 64-bit mode word from a serial ROM on the CPU board at power-on and cold reset (bit 0 of the ROM is SysAD bit 63) | p. 216-219, Table 8-1 | established |
| Revision-history list "Other Issues" includes "Remove Support for Little Endian", and "Remove R5K/RM7K references" | p. 234 | established as a written to-do; the outcome is unknown |
| Everything crossing the CRIME-to-MACE link is big-endian: "No support is available for switching endianness within the CMI"; a doubleword goes as two 32-bit words, high word first | p. 66-67 (section 4.3.1.1, Figure 4-8); MACE spec p. 170 (section 10.1.1.1) | established |
| Sub-block transfers carry an 8-bit byte mask numbered by big-endian position: to mask byte 7 (bits 7:0) assert mask bit 0 | p. 74, 76 | established |
| Every PIO client of CRIME takes a 64-bit data bus and an 8-bit mask, mask bit 0 covering data bits 7:0 and bit 7 covering bits 63:56 | p. 102-105, Table 5-4, Figures 5-3 to 5-5 | established |
| CPU interface registers accept doubleword accesses only. The memory-control and renderer registers carry the same restriction, and that sentence is the one marked "?" | p. 113 | established for the CPU interface registers; the other two: unknown |
| PCI bus masters see system memory twice: at `0x40000000` a "native endian" alias whose bytes "are passed through in the native order of the memory system", and at `0x0` a "reverse endian" alias in which sub-64-bit references have their bytes swapped "to the reverse endianness of the memory system" | p. 51-52 (Tables 3-5, 3-6); MACE spec p. 159-160 | established. Whether "the memory system's order" follows the CPU strap: unknown |
| The specification says nothing about how a little-endian processor's sub-doubleword PIO or memory access is turned into mask and data lanes | searched | unknown |

CRIME 1.5 is meant to describe the R10000 and R12000 only, but the specification
still carries R5000 text (Table 5-9 bits 13:12 and bit 10, about twenty R5K
mentions and the to-do above). The R5000 O2 has an earlier CRIME, whose
specification is not in the Library (searched by title and subject; not
repeated by the reviewer). The model's `legacy-software` profile (ID `0xa1`) is
that CRIME as far as captures show, but it is also the profile the model's `o2`
product uses for every CPU, R10000 included (`o2.c` product defaults;
`crime.rst`: published O2 captures read `0xa1`). So both profiles need the bit 8
hunk, and the split of revisions by CPU is not a fact. The `Big_Endian` input is the
only CRIME-side byte-order input an R5000 system could use, and the R5000
module's own wiring of it is unknown.

### 1.2 MACE

| Fact | Where | Rating |
|---|---|---|
| No register, in the PCI host bridge or elsewhere, selects a byte order or a swap. The PCI control register (Table 85) has interrupt enables, arbitration, read-ahead, SERR, parity-response and invalidate-on-interrupt bits | MACE spec p. 164-165 | established |
| The feature list's "selectable byte swapper for bus master traffic" is the address-selected pair of views: the lower 1 GiB of PCI memory is a byte-swapped view of host memory and `0x40000000` to `0x7fffffff` a native view; "devices that need to byte swap DMA should be steered to the byte swapped view" | p. 8, 159-160 | established. The O2 model reverses the two roles, an approximation recorded in `mace.rst` |
| Peripheral, audio, PS/2, I2C, timer and Ethernet registers are defined on 64-bit boundaries and accessed with 64-bit PIO | p. 32 (video), 62 (audio, ISA), 70 (Ethernet), 122, 140 (PS/2), 148 (timers) | established |
| PCI host bridge registers are 32-bit. CONFIG_ADDRESS and the first four registers take word accesses only; CONFIG_DATA takes byte, halfword, three-byte and word accesses | p. 161-162, Table 82 | established |
| The bug list is headed "Host Bridge Rev 0": PCI I/O cycles carry a 4-byte-aligned address, so byte and halfword I/O accesses may not work. MACE 2.0 has host bridge revision 1, and nothing says whether rev 1 still has this fault | p. 165, 167 | established for rev 0; for rev 1: unknown |
| Serial DMA words pack four control bytes in the high 32 bits and four data bytes in the low 32 bits, "in big endian format" | p. 129 | established |
| Ethernet transmit headers, concatenation pointers and both status vectors are 64-bit words defined by bit fields; the order of packet bytes within the words is not stated | p. 78-81 | established for the fields; byte order of payload: unknown |
| Video pixel formats for DMA are "big endian only" | p. 11, 27 | established |
| UART and calendar clock are byte-wide ISA devices | p. 8, 121 | established. The data position inside the doubleword (byte 7, bits 7:0): software expectation, chips MACE readings |

### 1.3 GBE

GBE has no byte-order control. Its link to CRIME carries "data ... always sent in
big endian order" (p. 7). Registers are 32-bit PIO, 32-bit aligned (p. 5-7, 34).
Pixels "appear in big endian format within the 256 bit memory width, where the
least significant word corresponds to the leftmost screen pixel" (p. 14), which
read on a big-endian bus would put the leftmost pixel at the highest address; the
model chose the opposite and the question is **unknown** (`gbe.rst`). All
**established** except where marked.

### 1.4 Bridge as the pattern

Bridge, the XIO-to-PCI chip of the Octane and Origin families, is the byte-order
design the owner pointed to, and the O2 chips lack nearly all of it. Bridge rev
4.0 has a system endian bit (control bit 9 `SYS_END`, reset 1 big; p. 22), per-device
and per-path swap bits (`DEV_SWAP` p. 43; `IO_SWAP`, `MEM_SWAP` p. 22;
`SWAP_DIRECT`, `SWAP_PMU` p. 42-43) and lane tables for both system endians
(Appendix A, Tables 65 to 96, p. 132-148). The Crosstalk data section is
endian-independent and only the byte numbering follows `SYS_END` (p. 87, 99). The
QEMU Bridge model stores `SYS_END` and always places bytes for a big-endian system
(`bridge.rst`), so Bridge's little-endian tables are not modelled either. The O2
has the status bit (CRIME control bit 8, a strap's report), MACE's two
address-selected views and no per-path swap, so a faithful little-endian O2 has
nothing to hang a "documented control bit" on, and bit 8 documents nothing about
lanes.

### 1.5 What this leaves open

The documents establish the structure: clients behind CRIME see big-endian 64-bit
data and a big-endian byte mask, and only CRIME's processor interface can convert
for a little-endian CPU. They do not establish the conversion, or that any CRIME
revision does one at all. The model's rule is therefore an approximation chosen
to add no invented device behaviour (section 3.2).

## 2. How the CPU's byte order is selected

| CPU | Mechanism | Rating |
|---|---|---|
| R10000, R12000 | Mode bit 15 (`MemEnd`) in the mode word that CRIME reads from the serial ROM on the CPU board, copied into Config0.BE at cold reset. Software cannot change it | established: CRIME spec p. 216-219 and the R10000 manual as recorded in `docs/datasheets/o2-r10000-module.md` |
| R5000 | A 256-bit mode stream read through ModeIn at VccOk; stream bit 8 (EndBit) is ORed with a BigEndian input pin. Config.BE is read-only; software cannot change the system interface's order. Status.RE reverses user mode only | established for the CPU (NEC VR5000 manual, as recorded in the feasibility note; not re-read). The O2 module's wiring of EndBit, the pin and CRIME's input: unknown. A module with a replaceable mode PROM: observed for the RM5271 module, inferred for the owner's |

Today `o2.c` forces `big-endian=true` on the CPU. The CPU model already takes
Config0.BE from its `big-endian` property at reset (`cpu.c`, and `r5000.c` for the
R5000), so the only thing that stops a little-endian CPU is that literal. The
byte order is a machine configuration labelled as standing in for a reprogrammed
mode PROM. It is not a run-time option and not a guest-visible setting, because
the hardware latches it at reset and a CRIME cold reset re-reads the same strap.

**Design.**

1. **A catalogue setting, not an offering field.** The offering rework already
   has the pattern: the `ec` and `ep` settings (`scripts/sgi_model/settings.py`)
   target CPU properties, and the launcher turns a chosen value into a `-cpu` or
   `-global` option. The byte order is one more such setting, default big,
   offered on the `o2` product's R10000 and R5000 offerings. Its description
   carries the label ("mode PROM reprogrammed; approximation") and no factory
   offering changes. This replaces the first draft's `byte-order` offering field,
   compile-time check and specimen offering.
   One catch to settle in the implementation: the launcher's `cpu` target form
   prefixes the part name (`tools/origami_lib/settings.py` writes
   `r10000-<property>`), and `big-endian` is a base-class property with no
   prefixed twin. The smallest fit is the existing `global` target form with the
   CPU base type as the device (`-global mips64-cpu.big-endian=off`), as
   `brick-serial` and `debug-switches` do for their devices. That `-global` on
   the base type reaches the CPU `o2.c` creates is **unverified** (nothing was
   run for this note); `o2_apply_processor` already relies on `-cpu` and
   `-global` values for `reset-mode`.
2. **`o2.c` reads the property.** After the CPU is created, `o2.c` reads
   `big-endian` instead of forcing it, and sets CRIME's `cpu-big-endian` from the
   value. There is one source and so nothing for two components to disagree on; no
   agreement check is built.
3. **The R10000 reset word needs no change.** The catalogue word `0x00198603` has
   bit 15 set. `mips_r10k_reset_mode_validate` checks only the cache geometry,
   and `cpu.c` deposits the `big-endian` value over Config0 bit 15 after taking
   the word, so a stale bit 15 is silently overridden, not refused. A
   little-endian R10000 therefore reads Config0 with bit 15 clear (the register
   test profile's word reads `0x6c192603` little-endian against `0x6c19a603`
   big-endian, observed in the spike; the product word gives `0x6c190603` by
   arithmetic, not yet observed). The approximation is that the board's word is
   not the strap. The word is a legal one and not the board's, as today.
4. **The O2+ stays big-endian.** Its R12000 word is `0x011a8603` (bit 15 set).
   For R12000 and R16000 the CPU validator compares bit 15 with `big-endian`
   (`r10k_cpu.c`), and `o2.c` requires a big-endian CPU (`o2_apply_processor`).
   The setting is not offered on `o2plus`, and the existing refusal stays; a
   little-endian O2+ would need the word `0x011a0603` and both checks changed
   together, which no consumer needs.
5. **R5000.** Config.BE follows the same property in the CPU model. The module's
   wiring is unknown, so the R5000 little-endian offering is an approximation
   like `ec` and `ep`. It also needs those two settings (`ec=3 ep=5` in tests).
6. **Firmware.** Nothing changes. `o2-rom.c` copies the file into the ROM-device
   storage and `o2.c` reads no image fields. The spike observed that flash is
   byte-invariant under a ROM-device mapping: bytes 01 to 08 read as
   `0x0807060504030201` for a little-endian CPU and `0x0102030405060708` for a
   big-endian one, with instruction fetch working. The image's own segment sums
   are the firmware's concern.

## 3. The model

### 3.1 Three paths

| Path | What | Where the byte order is applied |
|---|---|---|
| CPU to client (programmed I/O) | CRIME, MACE, GBE and PCI-window registers, the byte devices behind MACE, flash data and programming | at the CPU access, by QEMU's memory core (section 3.2) |
| CPU to memory | RAM and its aliases, cached and uncached | in the CPU's translated access, directly to host memory; one byte array |
| Agent to memory (DMA) | MACE Ethernet, serial, audio and video DMA; PCI bus masters; GBE; the CRIME renderer and memory-transfer engine | in each agent's own code, which reads and writes the big-endian wire formats from the same byte array |

### 3.2 The rule and the alternatives

**Adopted rule (approximation).** For an access of *n* bytes at address *a* the
little-endian CPU reaches the same device bytes at *a* to *a* + *n* - 1 that a
big-endian CPU's access of *n* bytes at *a* reaches, and reads them as a
little-endian integer. The result is the byte reversal of the big-endian result.

The model's rule is an emulator convention. The chips page infers pass-through instead (see
[windo2-nt-platform.md](windo2-nt-platform.md#3-1-register-access-and-byte-order)), so the windo2 HAL and drivers read
the CRIME ID at start-up and follow whichever rule it shows.

QEMU does this already. Each client's region declares `DEVICE_BIG_ENDIAN`; the
translator takes the access's order from Config0.BE; the memory core swaps the
value when the two differ. The spike observed it with the regions untouched (CRIME
ID `ld` returned `0xb100000000000000`; a wide store to the UART printed `ABCD`
where the big-endian CPU printed `DCBA`). No handler in `mace*.c`, `crime.c`,
`gbe.c`, `o2.c`, the Ethernet model or `ds1685.c` consults the CPU's order
(searched for endianness queries; the audio model's `HOST_BIG_ENDIAN` is the
host's). The existing little-endian region declarations are the UART
(`mace.c`), `ds1685.c`, `aic7880.c` and the MACE PCI-side tables; they are
byte-wide with address-ignoring handlers, or on the PCI side where the CPU does
not appear. For a byte-array target such as RAM, flash, a framebuffer or UART data
this is also the only sensible view. For a register it means the processor sees
the register as bytes at addresses, the way a driver sees any big-endian
peripheral on a little-endian CPU.

Evidence for the rule is structural and **inferred**. The clients are defined by
big-endian numbering plus a byte mask, MACE's word registers and byte devices are
decoded by address, and the link has no endian switch (section 1.1). The CPU
manual's statement that a doubleword carries the same 64-bit pattern in both modes
(NEC VR5000 manual Table 15-14, as recorded in the feasibility note) is about the
processor pins and does not say what CRIME does with it.

Alternatives, none adopted, each defined so that evidence can pick between them:

| Candidate | What CRIME would have to do | CRIME ID `ld` at `+0` | MACE PCI revision `lw` at `0x1f08000c` | CONFIG_DATA `lbu` at `+0`, ID dword `0x80789004` | Model cost |
|---|---|---|---|---|---|
| **Byte address** (adopted) | Preserve byte addresses (reverse the doubleword on SysAD) | `0xb100000000000000` | `0x01000000` | `0x80` | none |
| **Value steered** (the spike's choice) | Pass 64-bit patterns and steer each narrower access so the CPU's own integer reads the register value | `0xb1` | `1` | `0x04` | every client needs a rule per width; no document describes any |
| **Lane straight** | Nothing: keep SysAD lanes, compute the mask from the little-endian lane | `0xb1` | the register at `0x1f080008` (address XOR 4) | not reachable (address XOR 7) | flash, byte devices and DMA memory all read through an XOR-7 permutation |

The second row is what the spike implemented and what the NT platform note assumed
as its default; its only support is the NEC doubleword statement. The third is the
cheapest hardware, but it puts MACE's word registers out of reach of any word
access, so it could not have been what a working little-endian system was built
on without further logic. Both are **unknown** as hardware.

The adopted rule stays an **approximation** with these limits and checks:

- Limit: no hardware shows a little-endian CPU on CRIME or MACE. The model
  presents the byte-address view in a setting labelled as a reprogrammed mode PROM.
- Discriminating test: the CPU-driven rows in section 6 give values that differ
  under the other two candidates for the same access. A hardware read on a
  little-endian module, or a captured SysAD transaction, would settle it
  (section 8).
- Independent evidence review before it lands, as for any contract change.

### 3.3 Region classes

| Class and model regions | Order is | Big-endian CPU today | Little-endian CPU under the adopted rule | Rating of the little-endian row | Discriminating test |
|---|---|---|---|---|---|
| **CRIME 64-bit registers**: CPU interface, memory control (`0x14000000` and up) | fixed: client takes a big-endian doubleword and mask | doubleword only; ID reads `0xb1`; control reads `0x120` (`0x100` legacy, plus the check bits once written) | `ld` returns the byte reversal (`0xb100000000000000`); other widths refused as today; control bit 8 reads 0 | approximation; bit 8 value inferred | CPU-driven `ld`/`sd`; bit 8 read in both profiles |
| **CRIME renderer parameter registers** | fixed: a doubleword, or a 4-byte access with a recorded big-endian lane policy (`crime.c`) | both widths accepted | the same bytes at the same addresses, byte-reversed for each width | approximation | none beyond the invariance of the rule |
| **CRIME legacy 4-byte reads** (`prom-id-word`, timer low word, bank controls; legacy profile) | fixed: high word at `+0`, low word at `+4` | word at `+4` returns the low half | the same word, byte-reversed: `lwu` at `+4` of ID `0xb1` returns `0xb1000000` | approximation | CPU-driven `lwu` |
| **MACE 64-bit blocks**: peripheral, audio, PS/2, I2C, timers, Ethernet, video, identity, serial DMA | fixed | doubleword only | `ld` byte-reversed, e.g. MACE ID `0x20` reads `0x2000000000000000` | approximation | `ld` of the identity block |
| **MACE PCI host bridge registers** (`0x1f080000`) | fixed: 32-bit word at `+0` high half, `+4` low half | word accesses; config data also byte and halfword, mirrored (config byte 3 at `+0`) | `lw` returns the byte-reversed register (to select device 1 software writes `0x00080000`, not `0x800`); config data bytes by address, as today | approximation | `sw`/`lw` at CONFIG_ADDRESS, `lbu` at CONFIG_DATA +0..+3 |
| **MACE PCI windows** (`0x1a000000`, high window; PCI I/O at `0x18000000` is not modelled) | fixed; the model's byte rule is an approximation | 1- and 4-byte accesses; byte lane swap for 1-byte accesses | the same bytes at the same addresses; value byte-reversed for words; 1-byte unchanged | approximation | byte and word reads of an AIC-7880 register |
| **Byte devices behind MACE**: UART at `0x1f390000`, `0x1f398000`; DS1685 at `0x1f3a0000` | fixed: bytes; regions declared little-endian and one-byte | wide store splits into ascending bytes in the CPU's order | a wide store splits in the little-endian CPU's order: `sw 0x44434241` prints `ABCD`; byte accesses identical | observed (spike) for the split; the data position inside the doubleword: unknown | CPU-driven wide stores |
| **Flash** (`0x1fc00000`, AT29C040A) | fixed: byte array | direct reads; programming as byte writes | direct reads of the image bytes; programming unchanged | observed (spike, ROM-device reads and fetch); programming path not run: unknown | fetch plus `ld/lwu/lhu/lbu` of a known image |
| **GBE registers** (`0x16000000`) | fixed: 32-bit big-endian | 4- to 8-byte accesses | `lw` returns the byte-reversed register | approximation | CPU-driven `lw` of a register with a known value |
| **RAM and aliases** | byte array | direct in the register-test profile. In the product profile cached accesses at low addresses go through `o2_private_ops`, a big-endian I/O region | the same, one byte array; instruction fetch from RAM | observed (the spike stored results to RAM under a little-endian CPU, register-test profile); the aliases and the product routing were not run: unknown | store and read back at all widths |
| **DMA structures in memory**: Ethernet command, pointer and status words, serial pairs, audio and video words, GBE tile pointers, DID entries, pixels | fixed big-endian fields (sections 1.2, 1.3) | agents use big-endian loads and stores | unchanged; a little-endian driver writes the big-endian layout, so a 64-bit descriptor is stored byte-reversed | inferred (memory image is by byte address) | one CPU-driven store of a reversed constant (section 6) |
| **PCI bus-master memory views** | fixed by address: `0x40000000` native, `0x0` reverse per the specification; the model reverses the roles | approximation as in `mace.rst` | unchanged. The view code takes no CPU input, so the claim follows from the code, not from a run. Which view a little-endian driver needs to keep byte addresses: unknown | inferred (unchanged); unknown (which view) | none can fail for the CPU: a PCI master never passes through it |

### 3.4 Widths

The reference is the CRIME ID register in the 1.5 profile, bytes
`00 00 00 00 00 00 00 b1` at `+0` to `+7`; the narrower rows apply where a client
accepts the width.

| Access | Big-endian CPU | Little-endian CPU |
|---|---|---|
| 8 bytes at `+0` | `0x00000000000000b1` | `0xb100000000000000` |
| 4 bytes at `+4` | `0x000000b1` | `0xb1000000` |
| 2 bytes at `+6` | `0x00b1` | `0xb100` |
| 1 byte at `+7` | `0xb1` | `0xb1` |

Stores use the same mapping in reverse. The device decides which widths are
valid, so a little-endian CPU gets the same bus errors as a big-endian one for the
same address and width. Unaligned accesses are forwarded as issued and the client
decides, as today.

### 3.5 DMA and memory

Memory is one byte array that the CPU and every agent address by byte. The agents
already read and write the specified big-endian layouts (`ldq_be_p` and friends
in the Ethernet, audio, video and GBE code); under the adopted rule none of that
changes. What changes is what the driver must do: write big-endian fields. Packet
and sector bytes are plain bytes.

The PCI views are unchanged by the CPU's order, because the PCI side is
little-endian and the CPU side is the byte array. For a little-endian CPU and a
little-endian PCI device the useful view is the one that preserves byte
addresses. The specification calls that the native view at `0x40000000`; the
model reverses the two views, a recorded approximation tuned to IRIX. Until the
role question is settled (section 8), any NT code that picks a view says which it
assumed.

### 3.6 What changes in code

- **CRIME** (`crime.c`, `crime.h`): a `cpu-big-endian` property (default true).
  Control bit 8 reads as that property in both profiles. Bit 8 stays read-only;
  the legacy profile accepts and ignores it as today. The property joins the
  existing configuration byte (bit 4 of `s->configuration`, built in
  `crime_realize` and sent with `VMSTATE_UINT8_EQUAL`), so a source and
  destination that differ refuse to migrate, as for the other profile inputs. No
  new vmstate field.
  The hunk is written after the pending change that lets the legacy control
  register hold the check bits (`origin/o2-crime-control-r5000-20261122`,
  `34fc4d8b557`). That change rewrites the same `case 0x0008` read, to
  `0x100 | control_check << 12`, and the legacy write acceptance. This work reads
  bit 8 from the property inside that expression and changes nothing in the
  acceptance mask.
- **Machine** (`o2.c`, two hunks against the offering rework, head
  `df1bab5d7ab` on the branch `sgi-origami-o2-offerings-20261122`, six commits
  above the published integration tip `89263097412`, on no remote): the
  `big-endian=true` literal in `o2_init` (line 2065 there) becomes a read of the
  property, and `qdev_prop_set_bit(crime, "cpu-big-endian", ...)` goes beside the
  other CRIME property sets (about line 2136). The `prom_sb64_reset` block and the
  R12000 `requires a big-endian CPU` check (1664) are unchanged, so
  nothing else in `o2.c` moves.
- **Catalogue**: one setting entry in `scripts/sgi_model/settings.py`, one
  `_entry` for the `o2` product's R10000 and R5000 offerings, and the regenerated
  `sgi-machines.json`, `sn-model.json` and `settings.rst`. The R5000 offering
  commit (`4a9dfeaaa2f`) touched 14 files, but most of them add the module
  itself; the `ec` and `ep` share was `settings.py` (+11), the product entries,
  the generator test and the catalogue launch test. Generated files are
  regenerated, not hand-edited.
- Nothing in `mace*.c`, `gbe.c`, the Ethernet, serial, audio, video or flash
  models, and no region declaration changes.
- Not byte order, but needed for NT: the PCI low I/O window at `0x18000000`
  (32 MiB) is not modelled. It is separate work in `mace.c`.

Production lines added, to be re-counted against the diff when it exists: about
10 in `crime.c` and `crime.h`, about 6 in `o2.c`, about 12 in the catalogue
script and product layer, plus the regenerated files.

### 3.7 Implications for the NT platform layer

The [NT platform design](windo2-nt-platform.md) takes as its default lane policy
"the CPU's own byte order reaches the device unchanged", which is the spike's
value-steered candidate. Under the adopted rule that default is wrong for the
model and for the hardware hypothesis the model stands for:

- 64-bit CRIME and MACE registers: `ld` then byte-swap, byte-swap then `sd`.
- 32-bit registers (MACE PCI bridge, GBE): word byte-swap in both directions.
- PCI configuration data: the existing big-endian byte rule (config byte 3 at
  `+0`); software selects a device by writing the byte-reversed address.
- PCI I/O and memory byte accesses inherit MACE's existing byte rule, which the
  big-endian model carries as an approximation. If that rule is hardware, a stock
  `aic78xx` driver cannot reach its registers and the planned fallback miniport
  is needed; if it is a Linux accessor convention it is not.
- DMA descriptors are big-endian; GBE 32-bit pixels have red in the lowest byte
  address, which is the colour-mask plan the display section already has.

The platform layer reaches every register through one `o2hw` access rule
([windo2 design](windo2-nt-platform.md), section 3.1); the width table is its test
target.

## 4. The QEMU mechanism

**Chosen: none at region level.** The byte order lives in the CPU (its
`big-endian` property drives the translator). Devices keep declaring the order of
their own registers, which is what QEMU's memory API means by region endianness,
and the memory core converts per access. This adds no state to migrate beyond the
one configuration bit.

Rejected, in one line each:

- Rewriting `mr->ops` after creation (the spike's header): it mutates a field the
  API treats as private, skips aliases and hides from later readers of the region.
- Choosing each region's ops table from a `cpu-big-endian` property: legal, but
  some twenty tables plus every handler that assumes a big-endian value, and it
  cannot express the lane-straight candidate.
- `DEVICE_NATIVE_ENDIAN` follows the target's order, not the CPU's property; a core
  flag for "follow the CPU" is a core change.
- A converter in front of the clients, built only for a little-endian CPU: held in
  reserve for the day evidence selects a different rule, designed then.

## 5. Manual pages required before code

Manual page before device is a hard rule. Each page follows
`docs/devel/sgi-manual-pages.rst`; check that trunk has not changed a page before
editing it. `crime.rst` is also edited by the pending control-register change
(section 3.6); the bit 8 text composes with it.

| Page | Facts to add | Ratings |
|---|---|---|
| `hardware/crime.rst` | Control bit 8 (reset "NA", read-only, 0 little-endian); the `Big_Endian` pin and the mode-stream source in 1.5; mode bit 15; "Remove Support for Little Endian" as a written to-do with unknown outcome; the CMI is big-endian with no switch; the PIO client interface's 64-bit data and big-endian mask; the PCI native and reverse views and the open question whether the memory system's order follows the strap. The model's reading of bit 8 from `cpu-big-endian`, and that no little-endian conversion exists in CRIME | established; inferred (bit 8 follows the strap); approximation (the model's reading); unknown (conversion) |
| `hardware/mace.rst` | No byte-order control exists; the byte swapper is the address-selected views; the CMI is big-endian; register widths; serial pair packing; the revision-0 PCI I/O address bug and the unknown for revision 1; a "little-endian CPU" section stating the byte-address rule per block, with the existing PCI window byte rule and the unknown whether it is hardware or a driver convention | established; software expectation; approximation; unknown |
| `ip32.rst` | CPU byte order as a catalogue setting standing in for a reprogrammed mode PROM; the O2+ refusal; what is and is not modelled; the tests | approximation; observed |
| `hardware/r10000.rst` | Mode bit 15 as the byte order; the model overrides the word's bit 15 with the property | established (bit); approximation (override) |

A GBE pixel-position note joins `gbe.rst` only if the NT display work needs it.
No page is added for the Ethernet, DS1685, flash or AIC models, which do not
change; the rule is manual page before device, not a page per device the CPU can
reach. Hardware facts without a public basis stay in an Launcher datasheet stub
linking the pages. Nothing here needs one.

## 6. Tests

Tests in this section that go through `qtest_read*`/`qtest_write*` reach devices
through the address space and never through the CPU, so they cannot show anything
about byte order; the first draft's reruns of the existing suites and its DMA
round trips were of that kind and are dropped. What follows is either a device
property or a CPU-driven row.

1. **Big-endian unchanged.** The existing suites run with no modification and must
   pass as they do today, through `tools/qtest --src <worktree>` against a build
   made after the change: `sgi-crime-test`, `sgi-crime-legacy-test`,
   `sgi-o2-test` and the catalogue launch test (the o2 test alone took 225 s in
   the spike, over meson's 60 s default).
2. **CRIME property** (qtest, device side; direct reads are right here because
   the property is device state). With `cpu-big-endian=off`: control reads
   `0x20` in 1.5 and `0x00` in legacy; after the legacy write `0x3000` (what the
   start-up code writes when bit 8 reads 0) it reads `0x3000`. The default keeps
   `0x120` and `0x100`. Bit 8 stays read-only in both profiles.
3. **Migration refusal.** `sgi-crime-legacy-test` already has
   `test_feature_mismatch`, which starts a source with one profile input changed
   and a destination without, and asserts the incoming side fails and keeps its
   state, in both profiles. Extend it to take the value as well as the property
   name (it passes `=on` today) and add `cpu-big-endian` with `off` on the source.
4. **Machine wiring** (launch test). `-cpu R10000` with the setting off boots in
   the register-test profile; `qom-get` of CRIME's `cpu-big-endian` reads false;
   `info registers` shows Config0 bit 15 clear (`0x6c192603` in the register-test
   profile, the little-endian reset word approximation of section 2: the
   board's word has bit 15 set and loses it). The same machine with the setting
   on shows the unchanged `0x6c19a603`. `o2plus` with it off is refused with
   `requires a big-endian CPU`.
5. **CPU-driven table, the only test that can fail on the access path.** A new
   test, `tests/qtest/o2-little-endian-test.c`, starts from the spike's
   (`origin/sgi-origami-o2-le-spike`, `ce31f398f2a`, 387 lines for two CPUs): a
   hand-assembled flash image built per byte order runs from `0xbfc00000`, makes
   each access and stores the results and a bus-error count to RAM, and the test
   reads them back. Run on the R10000 in the register-test profile, once in 1.5
   and once with `crime-profile=legacy-software` (if the register-test profile
   cannot combine it with the legacy reads, that row waits for the product
   profile fixture), plus the big-endian run as the reference. The rows are
   those the table in section 3.2 shows differ between the candidates, plus the
   two the approximations need:

   | Row | Little-endian expected (written by hand) |
   |---|---|
   | CRIME ID `ld` at `+0` | `0xb100000000000000` |
   | CRIME control `ld`, 1.5 and legacy | `0x2000000000000000` and `0` |
   | CRIME legacy ID `lwu` at `+4` (with `prom-id-word`) | `0xa1000000` |
   | MACE identity `ld` | `0x2000000000000000` |
   | MACE PCI revision `lw` at `0x1f08000c` | `0x01000000` |
   | CONFIG_ADDRESS `sw 0x00080000` then `lw`; CONFIG_DATA `lbu` at `+0` | select device 1 and read it back byte-reversed; `0x80` of ID dword `0x80789004` |
   | AIC-7880 register through the PCI window, `lbu` and `lw` (needs the card on the bus) | byte as the big-endian run; word byte-reversed |
   | UART `sw 0x44434241` | prints `ABCD` |
   | Flash `ld/lwu/lhu/lbu` of a known image | byte-reversed values; fetch works |
   | GBE `lw` of a register with a known value | byte-reversed |
   | RAM `sd` of a byte-reversed constant | the same bytes in RAM as the big-endian run stores for the unreversed one; one agent (the qtest memory read) sees them |
   | CRIME `lw` at `+0` in 1.5 | refused as in the big-endian run (bus error count) |
   | Config0 | bit 15 clear (the reset word row of item 4, once more from the guest side) |

   The test prints a row only when the little-endian value differs from what the
   other two candidates would return for the same access; a row that cannot tell
   them apart is dropped. A refused-width row is kept because the rule says the
   same errors occur.
6. **Not tested, and said so.** The PCI bus-master views have no test that can
   fail with a little-endian CPU, because no view code takes a CPU input
   (searched, section 3.2); the claim is rated inferred. The R5000 gets one smoke
   row (boot to the fixture, Config0 bit 15 clear) once the product profile
   fixture runs under it; that depends on the R5000 and small-memory work, not on
   this change.

## 7. The plan

### 7.1 Handoff

Implementation is handed to the O2 model session, which owns `hw/mips/sgi/o2.c`
and `crime.c` on its integration branch. This note is its specification; no
separate series is built on top, and nobody else patches those files meanwhile.
Dependencies, as they stand when this was written:

- The offering rework is unpublished: it is the local worktree
  `o2-offerings-20261122` (six commits above `89263097412`; `o2.c` and `crime.c`
  as of `df1bab5d7ab` are unchanged at the worktree's current head
  `61ff29584b0`, checked by diff). The author of this note could not fetch it from
  a remote, so any line number above is against that branch and moves.
- The pending control-register change, `34fc4d8b557`, is not in the rework. The
  CRIME hunk goes after it.
- The rework already supplies what the first draft asked of it: processor
  admission by offering (`o2_selected_processor`) and the reset word taken from
  the catalogue in one place (`processor->mode_bits`).

Order inside another run:

| Step | Single purpose | Checks before it lands |
|---|---|---|
| 1 | Manual pages (section 5), documentation only | independent evidence review; cited pages and ratings re-read against the PDFs |
| 2 | CRIME `cpu-big-endian`, bit 8, configuration bit, tests 2 and 3 | reviewer builds and runs `sgi-crime-test` and `sgi-crime-legacy-test` |
| 3 | `o2.c` reads the property, the catalogue setting, regenerated files, test 4 | existing O2 suites unchanged and green; generated files regenerated, not hand-edited |
| 4 | The CPU-driven table, test 5, with a meson entry that sets its timeout | independent review; every row discriminating |

Reviews: every contract change needs an independent evidence review of the claims
it changes, and every model change a reviewer who builds it and runs the affected
qtests. The pull requests carry `hold` until clearance. Branches are rebased onto
the fetched integration tip and trunk before final review; the base and tested
revisions of both repositories are recorded.

Size budget: about 30 production lines (section 3.6) plus regenerated files; the
tests are the larger part. Comments are one or two lines; rationale is in the
commit messages. A converter or any `mace*.c` change in this series is a review
finding.

### 7.2 Held outside this change

The product-profile fixture failure the spike hit (its 1 GiB, AT29C040A big-endian
reference had not finished after about 100 seconds, on a host with load average
200 to 776, so time is the first suspicion, **inferred**) is a separate
investigation. It blocks only the R5000 smoke row and a product-profile run of the
table, not this change. It belongs in its own note or issue; nothing here depends
on its outcome.

## 8. What only real hardware can settle

Physical tests are a last resort and proposals only. The owner's systems are an
Origin 350, an Octane2 and an O2; none is assumed online. Each proposal below
needs the owner's explicit agreement with the unknown, the evidence already
tried, why the machine can answer, the smallest test, the safety precautions and
the owner's effort named. Reads are read-only, name each register's side effects
and exclude read-to-clear, FIFO and index-write registers (CONFIG_ADDRESS is an
index register and is excluded). Every result must be saved verbatim in the
evidence store before it is cited.

The decisive limit: the owner's O2 is a big-endian machine. **Nothing read from it
shows how CRIME or MACE treat a little-endian CPU.**

| Unknown | Why software and captures cannot settle it | Smallest check |
|---|---|---|
| What CRIME does for a little-endian CPU, at each width; whether CRIME 1.1 (R5000) or 1.5 supports it at all | No document describes it; the only text is a to-do to remove it | Only a module strapped little-endian settles it: a hardware modification (reprogrammed mode PROM plus a little-endian flash image), with the original retained. Not proposed here. A logic-analyser capture of SysAD and the mask on such a module would also do |
| The CRIME revision of the owner's O2, and whether bit 8 exists on it | The 1.1 specification is not in the Library | One 64-bit read at physical `0x14000000` (ID, hard-wired) and one at `0x14000008` (control; the feasibility note records that the specification lists neither as read-sensitive). Expect bit 8 = 1 on a big-endian module. Does not show little-endian behaviour. Whether the monitor can issue a 64-bit physical read is unconfirmed |
| Where the R5000 module gets its byte order, and whether the board wires CRIME's input from the same source | The module's wiring is undocumented | Passive photographs of the powered-off module: board number, any serial PROM near the CPU, the CPU marking. No reads |
| MACE host bridge revision (0 or 1), which decides whether PCI I/O byte and halfword accesses work at all | The revision-1 fix list is silent on the I/O address bug | One 32-bit read of `0x1f08000c`. The specification gives the read as revision information and the write as the invalidate; the read has no stated effect. A byte read of a PCI I/O register is not proposed, since it needs an index write |
| Whether MACE's byte rule for PCI windows is hardware or only a Linux accessor convention | The model's rule is taken from drivers | Offline first: the stock PROM's own accesses in the existing capture show which addresses it uses for known registers. Hardware only if that is inconclusive, and then via the monitor's own PCI commands, whose side effects the owner would be shown |
| Which DMA view swaps sub-doubleword data | The specification and the model disagree on the roles | Offline first: the PCI addresses the PROM programs into the AIC-7880 (bit 30 of an SCB or scatter-list pointer) in the capture. No hardware read |
| Pixel order inside GBE's 256-bit row | One sentence in the specification | Read the GBE normal-plane tile pointer register, read 32 bytes of that tile from RAM, and photograph the screen beside it. Read-only; I found no stated read side effect on the plane registers, and the plan must still name them |

Items that need no hardware at all: the two offline DMA checks, the model's own
tests, and a search of the Library for a CRIME 1.1 document. A documented CRIME 1.1
specification, if one exists, would outrank every inference in this note.

## Appendix: sources and what was not read

- CRIME 1.5 rev 0.3 (June 2, 1997), MACE 2.0, GBE 1.1: Library cache paths in
  section 1; SHA-256 `5420aa06...c925`, `ecbb6880...4aa`, `cc9e14e1...e7`. The
  copies under `docs/library/cache/datasheets/sgi/o2/` have the same page
  numbering but are not byte-identical files. The spec corrections in section 1
  (bit 10, bits 13:12, the "?" sentence, the MACE Table 85 bits, the 64-bit
  register page list) are taken from the reviewer's page citations; I did not
  re-open the PDFs for this revision.
- Bridge ASIC rev 4.0: `docs/library/cache/asic/sgi-bridge-asic-spec-rev4.0.pdf`,
  SHA-256 `8b30514b...01a`; Xbridge rev 0.5 carries the same `SYS_END` bit and the
  same tables renumbered (101 to 132), not read beyond that.
- Launcher `docs/research/windows-nt-mips/` notes and `docs/designs/windo2-nt-platform.md`.
- QEMU `origin/sgi-origami` at `31bd5b20a136`; the spike branch
  `sgi-origami-o2-le-spike` at `ce31f398f2a`; the integration branch's published
  tip `89263097412`; the unpublished offering rework at `df1bab5d7ab` (read from
  the local worktree's git objects, and `o2.c`, `crime.c`, `settings.py`,
  `tools/origami_lib/settings.py`, `sgi-cpu.c` against it); the pending
  control-register branch at `34fc4d8b557`. QEMU manual pages `ip32.rst`,
  `hardware/crime.rst`, `mace.rst`, `gbe.rst`.
- chips `origin/main` `bdbf144b`: README files for CRIME, MACE and GBE were searched
  for byte-order terms only. The search printed some readings of the IRIX kernel,
  including internal routine names; none is used here.
- Not read: `refs/irix-source/`, the restricted software tree, any HDL or sample
  driver source inside the MACE and GBE files. The NEC VR5000 manual was not
  re-read; its statements are quoted from the feasibility note.
- Not run: nothing was built or booted for this note, and the `-global` route in
  section 2 is untested. Every "observed" is the spike's observation, cited to
  its note.
