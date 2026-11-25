# Authentic firmware: the route by which each machine reaches NT

Status: design, nothing built. Not independently reviewed. QEMU and iris were read, not run. Every "observed" below is a
reading of a shipped binary or a result in the notebooks, and each emulator result is a result of that model, not of hardware.
Property and option names are placeholders until the owner names them.

Ratings are the six of QEMU's SGI manual pages: established, observed, software expectation, inferred, approximation, unknown.

Read against: shoji `main` `0648d66`, chips `27632d03` (`software/firmware/byte-order.md`, `devices/mc`, `platforms/ip27`,
`platforms/ip35`), and for the reset byte-order answers in section 7, chips `b7867f57` (Indy, O2, Octane) and `5d409c92` (Origin, Fuel, Tezro), QEMU `sgi-origami` `e5dd758b28e` for property names, and the iris `spike/indy-prom-hook` facts as
recorded in [indy-firmware-handoff](indy-firmware-handoff.md).

## Summary

- Today every machine reaches NT through something SGI's hardware does not have. The Indy patches 25 words into SGI's PROM at
  load. The O2, the Origins and the Octane run our ARC stage at the reset vector in place of the PROM, and an emulator property
  (`big-endian=off`, `x-cpu-byte-order`) makes the CPU little-endian. That is scaffolding, not a route.
- The authentic route is a ladder of four steps, the same on every machine:
  1. a 1:1 Rust rebuild of the stock PROM, proven identical by device-request traces.
  2. a little-endian build of that PROM, whose hardware set-up differs from step 1 in byte order and nothing else.
  3. the ARC interface NT needs, layered on top as Jazz firmware presented it (`ntarc`'s logic, no longer a replacement PROM).
  4. little-endian reached the way the hardware does it, with the emulator modelling the latch instead of a property that
     restarts the CPU.
- The machines differ most at step 4, because the byte-order source differs. The Indy has a real software route (write the
  CPU-board EEPROM, then `WR_ST`). The O2's source is a mode ROM that software cannot change. The Origin, Fuel and Octane
  sources are unknown, and no emulator model of an authentic latch for them should be written until the RE requests in section 7 are answered.
- The Indy's PROM hook cannot become a boot shim alone. The stock PROM tests Config bit 15 as the first thing after writing
  Config and calls its flip routine when the CPU is little-endian. It reads no RAM, restart block or marker first
  (established, listings of six images). The hook goes only when step 2 replaces SGI's PROM image, and the big-endian stub
  goes with it.
- The Octane stays emulator-only by ruling 15. Steps 1 to 3 still apply to it and are authentic. What remains declared is the
  byte-order latch and the low-RAM alias.

## 1. The ladder

| Step | What | Proof |
|---|---|---|
| 1 | Faithful rebuild: SGI's PROM behaviour in Rust, big-endian, built from the shipped binary, a spec in our words and then Rust ([pipeline](prom-rust-pipeline.md)) | Normalised traces equal to the stock run on every channel (device requests, CP0/TLB/cache/sync, RAM stores, serial, persistent stores), an empty divergence list, and a negative test per module: a one-byte change must move the first divergence |
| 2 | The same source built little-endian, plus one declared difference per machine where the reset path must change | The step 1 comparison under the byte-address rule of section 1.1, with the CPU strapped little-endian, and persistent stores equal byte for byte |
| 3 | The ARC layer: the interface NT's `osloader`, `setupldr` and `arcinst` call ([arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md)), added to the step 2 image behind a build option | With the option off, traces equal step 2's. With it on, the boot check for that machine reaches the desktop with devarc absent |
| 4 | The CPU becomes little-endian by the hardware's own reset latch, and the emulator models the latch | A qtest or iris test of each reset kind (cold re-latches, soft keeps) and the retirement of the emulator-only properties |

Interim routes keep running until a machine's step lands, because the desktop checks must stay green. Each is labelled with
its divergences, as the replan requires ([ntarc README](../../ntarc/README.md)).

### 1.1 Comparing a little-endian build with a big-endian trace

Step 2 compares against the step 1 trace, so a request record is (address, width, bytes in address order). It is not an
integer value. This is the byte-address rule the O2 design adopts ([o2-little-endian](o2-little-endian.md), section 3.2): a
little-endian CPU reaches the same bytes at the same addresses and reads them in its own order, so a 64-bit read comes back
byte-reversed. The comparison is only as strong as that rule. Where a chip's behaviour for a little-endian CPU is unknown (CRIME,
MACE, GBE, Hub and Crossbow 64-bit registers, HEART), agreement shows that our accessors are consistent with the rule. It does not
show what the chip does.

Two further rules keep step 2 honest:

- Formats SGI defined for its own software stay as SGI laid them out: the flash `env` segment, NVRAM, EEPROM words, KLCONFIG
  and the PROM's private tables. A little-endian build then writes the same persistent bytes as the stock one, which the
  persistent-store hash checks, and IRIX could read the same stores. Structures the ARC specification defines for the OS (the
  parameter block, tree, memory descriptors) follow NT's order. That is step 3.
- A discriminating test sits at a non-palindromic site. A word read from flash, a 64-bit register read, a stored halfword: build
  the accessor wrong and the trace must diverge there.

## 2. Where each machine stands

| Machine | Firmware that runs today | How the CPU becomes little-endian today | What is faux |
|---|---|---|---|
| Indy (IP24), Indigo2 (IP22) | SGI's stock PROM, patched at load by iris (one reset-path word and a 24-word hook), which loads a big-endian stub and then `ntarc` | The stub calls the PROM's own flip routine: EEPROM word 0 XOR `0x8400`, then `WR_ST`. The hook catches the little-endian restart | The patch (ruling 12 accepts it), the stub, iris's sub-word lane mirror (approximation), an NT environment block beside the PROM's own store |
| O2 (IP32) | `ntarc` as the whole flash image. A Rust PROM rebuild exists beside it: 90 of 91 modules, equal to stock to the menu ([prom notebook](../notebooks/prom.md)) | `big-endian=off` on the CPU | The PROM itself (CRIME banks, MACE and the SCSI controller are set up by `ntarc`, not by SGI's code), the CPU property, little-endian chipset behaviour (approximation) |
| Origin 200, 2000 (IP27) | `ntarc` as the flash image. The IP27 PROM rebuild is a hybrid that equals stock through `Discovering local IO` (5,822,940 requests) | `x-cpu-byte-order=little` before the first instruction | The PROM's Hub, Bridge, memory and PCI set-up, RAM size found by guarded reads, the property |
| Origin 300/350, Fuel, Tezro (IP35 family) | `ntarc` in flash. No rebuild started | as the Origin 200 | As above, and QEMU overwrites bytes `0x60` to `0xaf` of the image with a configuration record the real PROM builds from board EEPROM |
| Octane (IP30) | `ntarc` in flash. No rebuild started | as the Origin 200 | As above, and a HEART bank descriptor that only works with `x-heart-bank-wrap` |

## 3. Per machine

### 3.1 Indy and Indigo2

How the Indy is patched today, in two pieces. iris patches the PROM image in memory at load (hash-pinned, 25 words, no PROM
bytes committed) so that a little-endian restart reaches our code instead of the flip. A big-endian stub, loaded by the PROM from
a volume header like any program, stages `ntarc`, moves a RAM bank to physical 0, and calls the PROM's flip routine. The stub
exists because the PROM's ARCS is big-endian and only reachable before the flip. The patch exists because every restart
enters the PROM at its reset vector. Neither piece alone works.

What is known about the latch:

| Fact | Rating |
|---|---|
| The CPU-board serial EEPROM holds the CPU's mode stream. The MC sequences the reset pins, reads three bits for itself (the first is the MC's endian bit) and lets the CPU read its 256 bits. The R4000 takes byte order from stream bit 2 | established as design (MC specification sections 2.9 and 5.6, R4000 manual chapter 9) |
| Every held IP20, IP22 and IP24 PROM, after the reset vector, writes Config, reads it back, tests bit 15 and calls one flip routine only when the CPU is little-endian. The routine reads EEPROM word 0, XORs `0x8400` (bits 15 and 10), writes it back and stores `0x10000` to CPUCTRL0 (`WR_ST`). It has one caller, and it is the only writer of the byte-order bit in the PROM | established (chips `software/firmware/byte-order.md`, six images, listings read) |
| IP22 5.3 Rev E: test at `0xbfc003e8`, flip at `0xbfc01f00`. IP24 5.3 Rev B10: test at `0xbfc003e8`, flip at `0xbfc0a810`, call at `0xbfc003f4` in both | established |
| CPUCTRL0 bit 18 is the MC's little-endian select, bit 16 is `WR_ST`, bit 19 a warm reset. Linux's names for bits 17 and 18 are wrong | established (MC specification section 5.1, NetBSD `imcreg.h`) |
| `WR_ST` restarts the CPU and re-reads the EEPROM while DRAM refresh continues | `WR_ST` and refresh: established. That it re-reads the EEPROM: software expectation. The PROM source shows the intent (chips `b7867f57`), and no hardware run confirms it |
| A little-endian rebuild must set CPUCTRL0 bit 18 (`LITTLE`) itself. The stock flip stores only `0x10000` (`WR_ST`), which leaves bit 18 clear | inferred (chips `b7867f57`, `devices/mc`). The requirement is not stated verbatim in the held pages |
| The stock repair path may hang on a little-endian CPU. Its EEPROM accesses use the big-endian address, and `eerom_hold` has no timeout | inferred (chips `b7867f57`, IP22 reset page). Whether the access faults, is ignored, works, or hangs is unknown |
| Whether `WR_ST` leaves MEMCFG alone. The specification says it resets "most of" the MC | unknown |
| The little-endian restart after a wrong-way flip heals itself: the stock PROM flips the EEPROM back at the next reset | observed (iris), inferred for hardware |
| R5000 and R4600 modules: where they take byte order (R5000 has a BigEndian pin, R4600 manual not held) | unknown |
| The PROM part (mask ROM, EPROM or flash) and the EEPROM's write endurance | unknown |
| HPC3's PROM interface returns instruction bits, not bytes, so instruction words read the same in either order | established (HPC3 specification section 2.6.3.1) |
| HPC3 and DMA behaviour for a little-endian CPU beyond that | unknown. iris's lane mirror is an approximation |

Can the hook go? It cannot while the stock PROM is the only code at the reset vector. After the vector's jump, nothing
precedes the Config test and the flip call: no RAM read, no restart block, no marker. A boot shim alone would be thrown back to
big-endian at the next restart. The hook goes when step 2 lands, because our PROM image then holds the reset path. The
stub goes at the same time: a little-endian PROM with the ARC layer loads NT directly. On hardware, replacing the PROM is a part
swap, which ruling 11 puts outside the target. The Indy's hardware route is therefore faithful firmware plus declared
divergences, and the divergence list says "PROM image replaced".

Residual use of the existing mechanism: the chips table gives the flip call at `0xbfc003f4` in all six images, so the patch
could be extended to IP22 Rev E and the other revisions with no new reading. It is worth doing only if those PROMs are needed
before step 2.

Steps and tests:

| Step | Work | Discriminating test |
|---|---|---|
| 1 | Rebuild IP24 5.3 Rev B10 and IP22 5.3 Rev E, reset to the first console line first, as IP27 did | Request traces equal to the stock run in iris. iris is the only target, so agreement shows the same requests to the model and nothing about hardware. It needs iris's structured access trace for the Indy, which this design does not know to exist (RE-4 and the iris owner) |
| 2 | One reset-path difference: the Config.BE test inverted, so a big-endian start flips EEPROM word 0 to little-endian and restarts. The flip routine is reused. The EEPROM then holds the little-endian bit across power cycles | (a) Cold start, EEPROM big-endian: the PROM flips, restarts little-endian and reaches the menu. (b) Cold start, EEPROM little-endian: no flip. (c) Control: the stock PROM, EEPROM little-endian, flips back (observed). The PROM's own NVRAM bytes after a scripted session equal the big-endian build's |
| 3 | Layer behind the build option. The stub, the hook and the NT environment block retire | Option off equals step 2. Option on: `indy-desktop` with no volume-header disk, 10 of 10 boots, and the restart check |
| 4 | Already in iris as a spike: EEPROM word 0 read at cold start and re-read on `WR_ST`, `WRST` not re-reading | A test of each reset kind and of the MC's bit 18 following the EEPROM |

What iris must model, from which evidence: the EEPROM latch and `WR_ST` as above (MC specification 2.9, 5.1, 5.6 and the PROM's
own use), MC CPUCTRL0 bit 18 and CPUCTRL1's HPC endian bit following the EEPROM (chips `devices/mc`, written from the Indigo's MC and still to be matched to the IP22 and IP24 parts), and HPC3's PIO and DMA
byte order for a little-endian CPU (RE-3). iris work stays on spike branches.

At the end of the ladder what stays declared on the Indy: the replacement PROM part, and iris's little-endian lanes until RE-3.
The Indigo (IP20) has the same flip routine at different addresses ([windigo](windigo-nt-platform.md)) and follows the Indy.
The IP28 has no flip routine and an unknown mode source, so it is out of this design.

### 3.2 O2

What is known about the latch:

| Fact | Rating |
|---|---|
| R10000 mode bit 15 (`MemEnd`) is part of a 64-bit word that CRIME reads from a serial ROM on the CPU module at power-on and cold reset. Software cannot change it | established (CRIME specification p. 216 to 219, R10000 manual) |
| CRIME control bit 8 reports endianness read-only. Bit 11 starts a cold reset, which reads the same ROM again | established |
| R5000: a 256-bit mode stream through ModeIn, with stream bit 8 ORed with a BigEndian pin. The module's wiring and CRIME's `Big_Endian` input are not documented | established for the CPU, unknown for the module |
| A hobbyist report shows a replaceable serial mode PROM on an RM5271 O2 module | observed for that module, inferred for the owner's |
| Everything behind CRIME is big-endian by wiring. CRIME's revision history lists "Remove Support for Little Endian" | established. What a little-endian CPU gets from CRIME, MACE and GBE: unknown |
| No shipped O2 PROM tests Config bit 15 or writes a mode word | established for the start-up, inferred for the rest of the image |
| CRIME 1.5 has no pin that writes the R10000's mode ROM, and the PROM never writes a byte-order control | established for CRIME 1.5 and the PROM (chips `b7867f57`, `platforms/ip32/reset-byte-order`). In-circuit rewrite is inferred from the missing pin. Unknown for CRIME 1.1 to 1.4, the `BigEndian` strap and the part fitted |

There is no authentic software route on the O2. The only way to a little-endian O2 is a module whose mode ROM says so, which
is a hardware change. Ruling 11 declines it, so step 4 here is a declared module population, modelled as a hardware input
rather than a CPU flag. Ruling 23 defers the module photograph that would say whether the owner's module has a replaceable PROM.

Steps and tests:

| Step | Work | Discriminating test |
|---|---|---|
| 1 | Finish the rebuild. 90 of 91 modules are Rust (the 91st is a dead copy of the platform file) and the three comparisons are identical to the first `Option?` on the R10000 offering. Remaining: scenarios past the menu (graphical console, install, boot from disk), the R5000 offering, and iris as the second target | The existing comparer, plus the negative tests. One unexplained first difference from an older capture at request 343,076 is recorded and not investigated |
| 2 | Build `sloader`, `post1` and `firmware` from the same source with the CPU little-endian. The reset path needs no change: the O2 PROM never tests the bit | Section 1.1's comparison on the R10000 offering. Non-palindromic sites: the flash segment headers, a CRIME `ld`, the MACE PCI configuration register. The flash `env` segment must come out byte-identical |
| 3 | `ntarc`'s O2 logic replaces the PROM's ARCS table and loader modules behind the option. Its CRIME bank, MACE ISA and PCI set-up code is deleted, because the PROM did them. The AIC-7880 disk path moves to the PROM's rebuilt Adaptec module once that module serves a read (until then `ntarc`'s polled initiator stays, with the `aic-fifo-first` accommodation) | Option off equals step 2. On: `o2-desktop` |
| 4 | Replace `big-endian=off` with the mode ROM's contents as a property of the CPU module, latched at cold reset (power-on and CRIME bit 11), kept across soft reset, reported by CRIME bit 8 | qtest: cold reset re-latches, soft reset keeps, bit 8 follows. Retires the setting [o2-little-endian](o2-little-endian.md) section 2 designs |

The QEMU work (`o2.c`, `crime.c`) belongs to the O2 model session. This design asks for it and does not edit those files.

At the end of the ladder what stays declared: the little-endian module population, and the byte-address view of CRIME, MACE
and GBE (approximation).

### 3.3 Origin 200 and 2000 (IP27)

What is known about the latch ([byte-order-reset-ip27-ip35](../research/byte-order-reset-ip27-ip35.md)):

| Fact | Rating |
|---|---|
| The R10000 and R12000 load mode bits from the system data bus at power-on or cold reset. A soft reset keeps them. Status.RE reverses user mode only | established (R10000 manual pp. 160 to 165, 256, 336 to 339) |
| IP27 PROM 6.156 reads the 32-bit word at flash `0x64` (node-local `0x10000064`), writes it to Config, reads Config back and compares bits 15:0 and 24:16. A mismatch stores progress code `0xb4` and stops the processor. This is the only Config write in start-up | observed (two disassemblers) |
| Nothing on the cold path touches a Hub register that could carry mode bits | observed |
| The PROM triggers one whole-Hub reset on its first cold pass, after the mode check (a flag word with magic `0x52737430`, then `0x81` to a network-interface reset register). Whether a Hub reset reloads the mode bits | the reset: observed. The reload: unknown |
| The IP27 PROM's menu and the IO6 `flashcpu` tool take mode fields or a raw word, which can have any bit 15. Where the IP27 editor stores its answer was not traced. IO6's table of known configurations has eight rows, all with bit 15 set | observed for the prompts and table, unknown for the store |
| Every shipped mode word is big-endian | observed |
| Which agent drives the pins at reset: a strap on the node board, the Hub or board replaying the flash word, or a writable Config bit 15 | unknown |

What the hypotheses mean for step 4:

| If the source is | The authentic route | What stays declared |
|---|---|---|
| The flash word is replayed at reset | Reflash a little-endian PROM image whose word at `0x64` has bit 15 clear, then reset. Reflashing is a supported SGI operation, not a hardware change | Nothing for byte order |
| A strap on the node board | None in software | A node whose strap reads little-endian, as for the O2 module |
| Config bit 15 is writable | The PROM's own write of the word at `0x64` would flip the CPU mid-run. The R10000 manual says the bits are reset-latched, so this is unlikely and QEMU's model is already the opposite | Not modelled |

Steps and tests:

| Step | Work | Discriminating test |
|---|---|---|
| 1 | Continue the hybrid image past `Discovering local IO`: the rest of discovery, node numbering and boot-CPU election for two nodes (ruling 14), memory, KLCONFIG, console, the menu, Start System. Then a standalone image. The IO6 PROM after (ruling 13) | The comparer, to each new milestone, on `origin200`, then a two-node `origin2000` |
| 2 | Little-endian build. The word at `0x64` has bit 15 clear. Flash records are read with explicit big-endian accessors. The research note's dual-order reset vector is needed on hardware, where a fetch from flash is not known to be byte-invariant | An LE-strapped CPU reaches the same milestone with equal requests. A big-endian CPU with the little-endian word stores `0xb4` and calls the stock disable routine, exactly as the stock PROM does on any mismatch. Whether the CPU then halts on silicon is unknown, so the test checks the progress code and the routine call only. Both directions must hold |
| 3 | `ntarc`'s IP27 logic replaces the ARCS and loader modules. Its Bridge mapping, guarded RAM sizing and slot probing are deleted. The ISP1040 path reuses the PROM's driver (RE-8 asks whether it carries the part's microcode, which `ntarc` cannot supply) | Option off equals step 2. On: `origin200-desktop`, `origin2000-desktop`, restart and boot-variable checks |
| 4 | Blocked on RE-6. Meanwhile the property stays and is labelled | See section 5 |

What QEMU must model, from which evidence: a cold-reset path that reloads the CPUs' mode source and a soft reset that keeps
it, driven by the Hub's own reset registers (Hub port reset bit 0 is cold, inferred, chips `platforms/ip27/power-and-reset-domains`).
The PROM's first-pass Hub reset already restarts the model, so the sampling point exists. The source depends on RE-6. The Hub's
64-bit registers for a little-endian CPU stay an approximation (value-preserving or byte-reversed, the OrigiNT design allows
either).

### 3.4 Origin 300/350, Fuel and Tezro (IP35 family)

What is known ([byte-order-reset-ip27-ip35](../research/byte-order-reset-ip27-ip35.md), chips `platforms/ip35/boot-flash.md`):

| Fact | Rating |
|---|---|
| IP35 PROM 6.210 reads the mode word at flash `0x64` (node-local `0x18000064`), writes Config and compares it as IP27 does | observed |
| `setmodebits` (command `0x177`) rebuilds an 80-byte record at flash `0x60` to `0xaf` and reflashes the node's boot flash 256 bytes at a time. It accepts a raw mode word unmasked, so a stock PROM can write a little-endian word. It writes no Hub register to apply it, and ends "reset required" | observed |
| It refuses board class `0x4000` (the Fuel, which the PROM calls IP34) | observed |
| The board's EEPROM text record carries `CpuCfg0Reg`, and the PROM copies it into the flash record when it builds one | observed |
| The tool edits bits Config cannot show (secondary-cache tap 28:25, 29, 30, 31). Something must feed those to the CPU's mode pins from a store software can write | inferred, and it favours board-side replay (hypothesis B in the research note). A strap plus a PROM check still fits, so the source stays unknown |
| The IP35 PROM never resets on its first pass (the flag test branches to the next instruction) | observed |
| The L1 controller drives per-node reset. Its firmware was read for strings and tables only | unread |
| All 29 rows of the board table have bit 15 set | observed |
| The R10000 latches SysAD[24:0] into Config at cold reset. A soft reset keeps them | established (R10000 manual pp. 160 to 163, chips `5d409c92`, IP35 reset-mode-bits page) |
| The Hub (IP27) or Bedrock (IP35) replays the flash word onto SysAD at each cold reset. A board strap is the unknown alternative | replay: inferred. Strap: unknown. No source, binary or manual held excludes a strap (chips `5d409c92`) |
| IRIX `flash` keeps a cleared bit 15 on its default path. Only `-f` and `-F` force it to 1 | established for the prompts read in the IRIX 6.5.30 `flash` (chips `5d409c92`). The routine that composes `HubModeBits` was not read |
| `setmodebits` stores the node's soft-reset register after flashing and prints "reset required". A soft reset does not reload the mode bits, so the change applies only at a cold reset | established for the store (6.210 handler, step 6) and for the soft-reset rule (R10000 manual p. 163), both in chips `5d409c92` |
| The `0xb4` check compares Config bits 24:0 (mask `0x01ffffff`) with the flash word after `mtc0` and `mfc0`. A mismatch stores `0xb4` and calls a routine that disables the CPU | established for the compare and the call. Whether the disable halts the CPU on silicon is unknown |
| No byte-order control is named in the Bedrock headers or the PROM and IRIX code read | Named absence only. An unnamed control is unknown (chips `5d409c92`) |

Steps and tests as for the Origin 200, on PROM 6.210, after the IP27 pipeline has run. The QEMU change that the IP35 stage also
needs is not byte order. QEMU overwrites the image's configuration block with a record the real PROM builds from board
EEPROM, which is model-supplied firmware content. The model should instead carry the board's EEPROM text record (`CpuCfg0Reg` and
the other fields chips lists) and let the PROM, rebuilt or stock, build the record. Evidence: chips boot-flash page and its open
question on the board word (RE-7).

Tezro (IP53) and the Onyx 350 add the PIC. The PIC's `sys_end` is a bridge control and independent of the CPU latch
([ip35-nt-platform](ip35-nt-platform.md) section 2.3).

### 3.5 Octane and Octane2 (IP30)

What is known:

| Fact | Rating |
|---|---|
| HEART drives the mode bits at cold reset. Where it gets the word is undocumented and no known HEART bit selects byte order. HEART STATUS bit 8 reads set (big-endian) on the owner's Octane2 | established that the bit reads set (OCTANE Technical Report p. 2-16, a read), unknown for the source |
| MODE bit 23 `COLD_RST` and bit 22 `SW_RST`. Linux restarts an Octane with `COLD_RST`. The PROM sets `SW_RST` and polls. Whether either reloads the mode word | software expectation for the uses, unknown for the reload |
| None of 21 PROM images tests Config bit 15 or writes a mode word. The PROM tells soft reset and NMI from cold by Status.SR | established (listings), inferred absent for the rest of each image |
| HEART STATUS bit 8 (`BIG_ENDIAN`) is only ever read. No PROM image or shipped tree writes it, and the 23 Config reads test no bit 15 | inferred for the "only read" part: a mask scan of the HEART census, not a reading of every caller (chips `b7867f57`). Whether `SW_RST` or `COLD_RST` reloads the mode word is unknown |
| Below 512 MiB the only RAM is a 16 KiB window at 0, so NT's loader and kernel have no RAM at physical 0 | established for the owner's board |

Ruling 15 makes the Octane emulator-only, for the RAM and not the byte order. What stays authentic once steps 1 to 3 exist:
HEART's SDRAM and arbitration set-up, the Crossbow and Bridge configuration, the IOC3 UART and the ARC layer with its environment
store would all be SGI's code, proven by traces, with `ntarc`'s own set-up code deleted. What stays declared is two things:
the byte-order latch until RE-9 gives a source, and the one write that asks HEART for a bank at physical 0, which only works
with `x-heart-bank-wrap`. The layer must copy whatever it keeps from RAM before that write, as the Indy stub does for its remap.

Steps follow the Origin's. The Octane is last: it already reaches the desktop, and the pipeline reaches the IP30 PROM after
IP27 and IP35.

## 4. The ARC layer

The layer is the `ntarc` crate's logic: the 19 loader calls over a byte-granular disk layer, MBR, FAT and ISO 9660, an ARC 1.2
tree and memory list, the environment, and the ECOFF loader. It becomes a module group in the step 2 image, behind a build
option, replacing the PROM's ARCS vector and loader modules. It is not a second PROM.

Why in the image and not a program the PROM loads: NT's disk keeps its MBR and FAT layout, and the stock PROM reads only SGI
volume headers, so it cannot find a layer file on it. The Jazz firmware held its file systems itself. A layer in the image also
keeps step 2's trace proof intact, since option off is the step 2 build. The Indy under the stock PROM is the exception, because
there the layer must come from a volume-header disk until step 2 lands.

The stock PROMs refuse to execute an opposite-endian ELF (the warning string is in the IP27, IP30, IP32 and IP35 images, the
comparison itself unread). That is why every interim path starts a big-endian stage or replaces the PROM, and why the
little-endian PROM's loader must accept little-endian programs, which [arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md)
already lists as the inverted rule.

What `ntarc` loses at step 3: its hardware set-up (the PROM has done it) and, per machine and in time, its own device drivers.
The layer's disk back end should end up calling the PROM's own device modules, which carry the probing and timing SGI shipped.
Whether those modules can serve a byte-granular read through the layer is untested, so `ntarc`'s drivers stay until a test
shows it. Environment stores stay as the replan's section 4.2 has them. The Indy's NT block can retire once the PROM's own
EEPROM store is the writer, which the Indy HAL would need to follow.

## 5. The latch in the emulators

One model for all machines:

- A machine has one mode word source. A cold reset latches it into the CPUs. A soft reset or NMI keeps what was latched.
- Reset events are the machine's own: power-on, the Indy's `WR_ST`, the O2's CRIME bit 11, the Hub's reset registers, HEART's
  `COLD_RST`. A guest can trigger a reset only where the hardware lets it.
- The R10000 family already takes a `reset-mode` word whose bit 15 is the byte order (QEMU `sgi-cpu.c`). That word is the
  source. The separate `big-endian` flag becomes derived. If this needs a `target/mips` change it goes through the fork's
  core-carry rules, which this design does not assess.

This replaces the emulator-only properties:

| Property | Today | Retires when |
|---|---|---|
| `x-restart-entry` | Starts CPUs at a RAM entry, replacing the reset vector | Firmware sits at the reset vector (step 3, every machine). It is never hardware |
| `x-cpu-byte-order` | Restarts the running machine's CPUs in the chosen order | The source for that machine is modelled (step 4) |
| `big-endian=off` on the O2 | CPU flag | The mode ROM property |
| iris `prom_patch` and the big-endian stub | Hook plus staging | Step 2 on the Indy |
| `x-heart-bank-wrap` | Octane RAM at 0 | Stays. Declared |

Until evidence names the source, the model takes a labelled board input. For the Origin, Fuel and Octane no model of "the
flash word is replayed" should be written ahead of RE-6, RE-7 and RE-9, because it would invent hardware behaviour.

## 6. What stays declared at the end

| Machine | Declared |
|---|---|
| Indy, Indigo2 | Replacement PROM part. iris's little-endian lanes until RE-3 |
| O2 | Little-endian mode ROM population. Byte-address view of CRIME, MACE and GBE |
| Origin 200, 2000 | If the flash word is replayed, nothing for byte order. Otherwise a little-endian strap. Hub 64-bit register view |
| Origin 300/350, Fuel, Tezro | As the Origin, plus XBridge and PIC little-endian behaviour (rule R of the IP35 design) |
| Octane, Octane2 | The latch and the low-RAM alias (ruling 15) |

## 7. Requests to graphics-arch

Answers go in chips with its grades, from permitted sources only. Needed-by names the step each blocks.

| # | Ask | Needed by |
|---|---|---|
| RE-1 | IP22 5.3 Rev E and IP24 5.3 Rev B10: a second reader's confirmation of chips' pre-flip reading (vector to the `jal` at `0xbfc003f4`), and what the PROM does on the far side of a flip-induced restart. Does it distinguish that restart from power-on anywhere (Status.SR, a RAM flag, an MC register), and does it test or clear RAM and MEMCFG on it | Indy step 2 and divergence items 5, 6 and 10 of the handoff note |
| RE-2 | MC: which resets `WR_ST`, `WRST` and `SIN` apply to (MEMCFG, CPUCTRL0 bit 18, CPUCTRL1's HPC endian bit, DMA state), whether bit 18 reloads from the EEPROM on `WR_ST`, and the EEPROM word map (word 0 bits 15 and 10 and the three leading MC bits, word 17, the R4600 and R5000 variants). Also the part types: the PROM (mask, EPROM or flash, and what HPC3's write-enable is for) and the EEPROM | Indy step 4, and whether a PROM swap is the only hardware route |
| RE-3 | An `hpc3` unit (chips has `hpc3_enet` only): PIO and DMA byte order for a little-endian CPU on the SCSI, Ethernet and serial paths, DMA descriptor words, and the "little bit" in descriptors | Indy steps 2 and 3, iris |
| RE-4 | IP24 and IP22 PROM rebuild inputs: unpack, function list and module map, device accesses per function, test order, memory sizing, cache set-up, console selection, for the reset-to-first-console-line slice first | Indy step 1 |
| RE-5 | O2: the mode ROM word each module type carries, the R5000 stream layout and its EndBit or BigEndian pin wiring, whether CRIME 1.1 wires `Big_Endian`, and which CRIME revision removed little-endian support. Documents only (ruling 23 defers the photograph) | O2 step 4 |
| RE-6 | IP27: which agent drives the mode bits at cold reset. Trace where the PROM's raw-mode-bits editor, `fflash` and `powerflash`, IO6 `flashcpu` and IRIX `flash` store the word, find `get_endian` in the IP27 4.9 to 5.19 images, and read what the whole-Hub reset (`0x81` to the network-interface reset register) resets, including the CPUs. Add any Hub, node-board or service-guide text on reset configuration. Deliver "strap, replay or other" with a grade, and a table of reset kinds (cold or soft) per reset source | Origin step 4 |
| RE-7 | IP35: the same for Bedrock nodes. Read the L1 controller firmware's per-node reset for any mode, EEPROM-record or tap handling, the nested BaseIO image, who reads the board EEPROM text record at power-on and what `CpuCfg0Reg` feeds, whether a flash-and-reset or a power cycle applies a `setmodebits` change, and why class `0x4000` refuses. Also the layout of the board EEPROM text record for the model | IP35 step 4, and removing QEMU's configuration-block overwrite |
| RE-8 | Do the IP27 and IP35 PROMs carry ISP1040 and ISP12160 microcode, and how do they load it (mailbox sequence, checksum)? | Layer disk back end on a real part |
| RE-9 | IP30: the source of HEART STATUS bit 8, what `COLD_RST` and `SW_RST` reset and whether the CPUs re-latch (the PROM routine at `0xbfc30b6c` sets `SW_RST`), and any text on the width or wrap of a HEART bank base field | Octane step 4 and the alias question |

### Answers received

Chips commits `b7867f57` (IP22, IP32, IP30) and `5d409c92` (IP27, IP35). Each answer is partial, so each request stays open.
Nothing here closes an RE request outright.

| Request | Answered in part | Still open |
|---|---|---|
| RE-2 | Indy EEROM word 0 holds the MC endian bit (15) and the R4000 EndBit (10), and firmware can rewrite it through the MC (`b7867f57`) | Whether bit 18 reloads from the EEPROM on `WR_ST`: the PROM source shows the intent, no hardware confirms it. The three leading MC bits, word 17, and the R4600 and R5000 variants |
| RE-5 | CRIME 1.5 has no mode-ROM write pin (`b7867f57`, established for the R10000 path) | The R5000 stream layout and `EndBit` and `BigEndian` wiring on the module. Whether CRIME 1.1 wires `Big_Endian`. Which CRIME revision removed little-endian support. Whether the part is rewritable in circuit |
| RE-6 | The R10000 latches SysAD[24:0] at cold reset and a soft reset keeps them (established). Replay is inferred and a board strap is the unknown alternative (`5d409c92`, IP35). IRIX `flash` keeps a cleared bit 15 on its default path (`5d409c92`). The flash store is at `+0x64` in the record at `0x60` to `0xaf` | Which agent drives the mode bits on the Hub. The IP27 `get_endian` routine, which the 4.9 to 5.19 images name and which was not located. The whole-Hub reset at `0x81` and what it resets, including the CPUs. The reset-kind table for each source. The IP27 grade is the same reasoning as IP35's, not separately read |
| RE-7 | `setmodebits` soft-resets the node after flashing, and a soft reset does not reload the mode bits, so the change applies only at a cold reset (`5d409c92`, IP35). No byte-order control is named in the Bedrock. The L1 firmware sets no mode bits (strings only, `5d409c92`) | Whether a Bedrock cold reset applies the flashed word (replay, inferred). Whether the L1 per-node reset handles mode or EEPROM records (controller not read in full). What `CpuCfg0Reg` feeds. The BaseIO image. The board EEPROM text record layout |
| RE-9 | No shipped PROM or tree writes HEART STATUS bit 8. Software only reads it (inferred, mask scan, `b7867f57`) | The source of the bit. Whether `SW_RST` or `COLD_RST` reloads the mode word. The width or wrap of the bank base field |

Not in RE-1 to RE-9. Whether the stock repair path hangs on a little-endian CPU (section 3.1, inferred, unknown whether it
hangs). The owner should decide whether it becomes RE-10.

RE-1, RE-3, RE-4 and RE-8 received nothing from these commits.

## 8. What can start

- Ready now: the O2's step 2 (nothing blocks it), the IP27 hybrid beyond `Discovering local IO`, and the layer's build
  option and the option-off test on the machines that already have a rebuild.
- Blocked on RE: the Indy rebuild (RE-1, RE-4), any step 4 model of Origin, IP35 and Octane (RE-6, RE-7, RE-9), the Indy's
  step 4 as hardware-faithful iris (RE-2, RE-3).
- Blocked on others: the Indy trace needs iris's access trace. The O2 latch belongs to the O2 model session.

## 9. Decisions for the owner

1. **Layer placement.** In the image behind a build option (this design's lean), or a program the firmware loads from media.
2. **Origin latch before evidence.** Whether QEMU may model replay of the flash word as a labelled approximation ahead of
   RE-6. Lean: no, keep `x-cpu-byte-order` until answered.
3. **Names.** The mode-source properties and the layer's build option.
4. **iris.** The step 2 test loads an alternative PROM image. The current option is a hash-pinned patch of one image. Whether
   iris takes a PROM file is not known here.

## 10. Not verified

- Nothing was built or run. No emulator ran for this note.
- The QEMU property names and `reset-mode` behaviour come from reading `sgi-cpu.c` and the machine files, not from a run. The
  Octane design says an earlier change merged while the replan calls it held, and this note did not check.
- iris facts are from [indy-firmware-handoff](indy-firmware-handoff.md) and the spike note, not from the iris tree.
- Chips was read through a fetched `origin/main`. Its byte-order page is a pattern scan plus hand-read listings, and says so.
- That the PROMs' own device modules can back the ARC layer, and that they carry ISP microcode, are expectations.

## Sources

[byte-order-reset-ip27-ip35](../research/byte-order-reset-ip27-ip35.md), [ip22-ip28-feasibility](../research/ip22-ip28-feasibility.md),
[spike-indy-endian-iris](../research/spike-indy-endian-iris.md), [o2-feasibility](../research/o2-feasibility.md),
[octane-feasibility](../research/octane-feasibility.md), [octane-memory-escape](../research/octane-memory-escape.md),
[arcs-vs-nt-arc](../research/arcs-vs-nt-arc.md), [prom-knowledge-inventory](../research/prom-knowledge-inventory.md),
[prom-rust-pipeline](prom-rust-pipeline.md), [o2-little-endian](o2-little-endian.md),
[indy-firmware-handoff](indy-firmware-handoff.md), [origint-nt-platform](origint-nt-platform.md),
[ip35-nt-platform](ip35-nt-platform.md), [octane-nt-platform](octane-nt-platform.md), the [prom notebook](../notebooks/prom.md),
the [ntarc README](../../ntarc/README.md), and chips `software/firmware/byte-order.md`, `devices/mc`,
`platforms/ip27/node-configuration.md`, `platforms/ip27/power-and-reset-domains.md`, `platforms/ip35/boot-flash.md`,
`devices/heart`. No IRIX source, restricted store, leaked Windows source or WRK was opened.
