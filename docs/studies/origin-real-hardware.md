# Origin family: desk study of the path to real hardware

Status: desk study, 2026-12-04. It covers the Origin 200 and Origin 2000 (IP27) and the Origin 300 and Origin 350 (IP35). Nothing here has run on a real machine, and nothing here runs one. It is the hardware half of the family's done line under [program plan section 1, item 8](../plans/program.md#1-when-a-machine-is-done): what the emulator assumed, what a hardware run would have to show, and the evidence for each assumption.

Every test in this page is a proposal. The program requires the owner's agreement before any run on a physical machine. Each proposal names the unknown, the evidence tried, the smallest test and its precautions. Reads are read-only, skip read-to-clear, FIFO and index-write registers, and are saved verbatim before anything cites them. Proof files go in the evidence store ([program plan, lanes and landing](../plans/program.md#lanes-and-landing)).

Ratings are copied from the designs that record each fact: established, observed, software expectation, inferred, approximation, unknown. "Observed" means seen on a QEMU model, and the designs say a model run shows what the model did, not the hardware. Where a design gives no rating, this page says so.

Source disclosure: this study was written from the designs, notebooks, decision records and status pages in this repository. No IRIX, Windows or WRK source was read.

## 1. The route in six steps

Each step after H0 needs the owner's agreement. Each test below names its precautions.

- **H0. Read-only identification.** Flash identity and mode word, the Timekeeper table read in full, the stock PROM's menu transcript. No flash contents change. The identity read is a command sequence, so it runs only with the other processors parked (F2).
- **H1. Stock PROM to the menu, then the chain loader's read-only `status` mode.** The transcript is compared with the model's at the same markers. No flash write.
- **H2. The first flash write.** The chain install erases and rewrites sector 0 once ([chain-load section 5](../designs/chain-load.md), rule 4). This is the step with no software recovery on a one-node machine.
- **H3. NT's stage and desktop on the board's own head and devices.** Network, serial, SCSI, audio, the RAD4 where fitted.
- **H4. `os_type` both ways** ([os-type sections 5 to 8](../designs/os-type.md)). It needs H2 and a Timekeeper write.
- **H5. Server and multiprocessor runs** on the machines that have them.

The firmware route that the hardware depends on is the chain loader. The rebuilt PROM, which the program names as the final route, depends on the same flash-word question (F1 below), so that question gates both routes.

H0 needs a read-only probe that the shim does not have. The shim's modes are `status`, `install`, `commit` and `restore`, and none reads the Timekeeper, a Hub or Bedrock identity, the Bridge or PIC configuration, or the memory window. The probe is written and host-tested before H0 is proposed. It runs from a volume header on a test disk, and that disk is prepared off the machine, because preparing it on the machine is a write.

## 2. Assumptions on the IP27 (Origin 200 and Origin 2000)

### F1. The flash mode word selects the byte order, and the Hub replays it at a cold reset

- **Relied on by:** the chain loader's switch to little-endian ([chain-load sections 1 and 3](../designs/chain-load.md)), the `os_type` flip ([os-type section 5](../designs/os-type.md)), and every little-endian start on an Origin.
- **Rating:** the R10000 takes its byte order from bit 15 at a cold reset and keeps it across a soft reset, **established** (R10000 manual, as cited in [ip35-nt-platform section 2.1](../designs/ip35-nt-platform.md)). That the Hub replays the flash word at each cold reset is **inferred** ([D-0025](../decisions/D-0025-origin-latch-modelled-as-replay.md); [chain-load risk 1](../designs/chain-load.md)). Whether a board strap drives the bits instead is **unknown** ([authentic-firmware section 3.4](../designs/authentic-firmware.md)).
- **What a real machine may do differently:** replay may not happen. A strap may drive the bits. Then the stock PROM reports `0xb4` and disables the processor ([chain-load risk 1](../designs/chain-load.md)). Every little-endian start on that machine depends on this one fact.
- **Test (proposal, H0 and H2).** H0 reads the mode word and the flash identity. The shim's `status` mode does this, but its identity read is a command sequence, so it runs after the other processors are parked (F2) ([chain-load section 3.1](../designs/chain-load.md), step 1). The decisive test is one cold reset with bit 15 changed. That is a flash write, so it is H2. On a two-node Origin 2000, node 1 can be reflashed from node 0 with the stock PROM's own flash command ([chain-load rule 7](../designs/chain-load.md)). On a one-node machine a failed erase has no software recovery, so an external programmer and a reprogrammed sector must be in hand before the write.

### F2. The flash part, its erase unit and its command set

- **Relied on by:** the erase and rewrite of sector 0 at install and at every switch back to IRIX ([chain-load sections 3.3 and 5](../designs/chain-load.md)).
- **Rating:** the IP27 part is a 1 MiB, 16-sector, byte-wide part, **established** (108-0170-001, pages 2 to 3; [chain-load section 3.3](../designs/chain-load.md), IP27 column). The erase unit of the sector that holds `+0x64` is **unknown** ([chain-load risk 6](../designs/chain-load.md)). The command set beyond the sequences the PROM uses is a **software expectation**. The IP35 part's geometry is in P1, not here.
- **What a real machine may do differently:** the erase may last longer or be a different unit. Interrupting the erase of sector 0 leaves a one-node machine unbootable until it is reprogrammed outside the machine (**established** flash physics; [chain-load risk 9](../designs/chain-load.md)).
- **Test (proposal, H0).** Read the flash identity (autoselect on the IP27) and read sector 0, the stock copy and the free tail, then keep the files with a checksum. Autoselect issues the reset, unlock and `0x90` command cycles, and while the part is in that mode a fetch from it returns ID words, not code. The stock PROM's other processors idle in that flash ([chain-load section 3.6](../designs/chain-load.md)), so the probe parks them first, as `install` does (`halt_other_processors` in the shim). The shim's `status` mode does not park them today, so the probe is a shim change, built and host-tested first. The other option is to read the mode word through plain array reads and leave autoselect to a later step. No flash contents change. The identity read must match the part the stock PROM's own probe accepts ([chain-load rule 1](../designs/chain-load.md)).

### F3. The stock PROM does the board's start-up work, and leaves its state behind

- **Relied on by:** the shim and the stage run on the state the stock PROM leaves. That is memory, Hub, Crossbow, Bridge, PCI assignment and the console ([origint section 4.2](../designs/origint-nt-platform.md)).
- **Rating:** **observed** on the model with SGI's PROM 6.156 ([origint section 6.2](../designs/origint-nt-platform.md)).
- **What a real machine may do differently:** after the PROM runs, the Hub has masks and pending bits set, the RT comparators may be armed, and the Bridge `INT_ENABLE` and IOC3 `SIO_IES` hold PROM values ([origint section 6.1](../designs/origint-nt-platform.md)). The model shows those values, not the real ones. The HAL clears what it needs and leaves the rest.
- **Test (proposal, H1).** Stop at the menu. Compare the transcript at the named markers with the model's. Reads are of the named PROM-set registers only, and read-to-clear interrupt status registers are skipped.

### F4. The Timekeeper NVRAM: the table, its checksum, and the `os_type` byte at `0x7c00`

- **Relied on by:** the boot variables ([origint section 4.10](../designs/origint-nt-platform.md)), the `os_type` byte and its checksum ([os-type sections 4 and 12](../designs/os-type.md)), and the early check that reads it.
- **Rating:** the part, an ST M48T35, and its window are **established** (chips `prom-environment`, cited in origint section 4.10). The table layout is **observed** on the model: revision 4 at `0x0e`, rows to `0x3905`, checksum at `0x4bc`, row for row against the IP27 table ([os-type section 4](../designs/os-type.md)). The stock PROM leaves `0x7c00` zero across boots, **observed** on the model with PROM 6.156 ([os-type section 10, item 2](../designs/os-type.md)). Whether IRIX writes near `0x7c00` is **unknown**; no IRIX disk for these machines was run ([os-type section 10, item 3](../designs/os-type.md)). The part size is **unknown** ([os-type section 10, item 4](../designs/os-type.md)).
- **What a real machine may do differently:** a lost battery loses the store, and a PROM that finds a bad store reinitialises it (observed on the model). Then `os_type` reads irix whatever was written. The design handles that case: the start sets `os_type` to the running mode and warns ([os-type section 5](../designs/os-type.md)). A changed board serial may clear the store; the model does not show it ([os-type section 10, item 1](../designs/os-type.md)).
- **Test (proposal, H0).** Read bytes `0x0000` to `0x7fff`, skipping the top eight clock bytes (the calendar registers, which the HAL reads through its own lanes; [origint section 4.10](../designs/origint-nt-platform.md)). Keep the file and its checksum result. Nothing is written. A write is needed only after this copy exists, and any write must keep the checksum right. On the model a bad checksum makes the IP27 PROM rewrite the checksum and the IP35 PROM reinitialise its rows ([os-type section 10](../designs/os-type.md)).

### F5. Byte lanes of the NVRAM and window: byte *n* at *n* XOR 3 under a little-endian Bridge

- **Relied on by:** every byte-wide read and write of the Timekeeper in the HAL and the stage. The model fix is in the 2026-12-04 origint notebook entry.
- **Rating:** **observed** on the model. The rule behind it is the Bridge's natural-lane rule B1 (**inferred**, read from OCR of the Bridge specification's tables 89 to 96; [origint section 2](../designs/origint-nt-platform.md)). The clock already reads through `Lanes(b, 3)` on the model.
- **What a real machine may do differently:** if the real lane mapping differs, each byte of the table, the checksum and `os_type` lands in the wrong place. The stock PROM would then see an invalid table and reinitialise it, which looks like lost settings.
- **Test (proposal, H0, read-only).** Read the table revision byte at `0x0e` through both readings, the plain offset and `n` XOR 3. On the model the table reads as valid through the `n` XOR 3 reading only ([origint notebook, 2026-12-04](../notebooks/origint.md)). Whichever reading returns 4 on the real board is its lane mapping. This is a read of a store the board already holds, so it is safe.

### F6. Hub register access: the swap constant, the KX window and the wired page

- **Relied on by:** every Hub access (`hub64` with `HubRegSwap`, default on; [origint section 4.1](../designs/origint-nt-platform.md)), the HAL's internal KX-window accesses (section 4.3a), and the wired 16 MiB page that every driver access uses (section 4.3b).
- **Rating:** the model gives a little-endian CPU a byte-reversed 64-bit Hub register, **observed** (spike, [origint section 2](../designs/origint-nt-platform.md)). That hardware keeps a doubleword's value unchanged is **inferred** from the R10000 lane rule. The KX window is **observed** from the NEC reading and the review (section 4.3a). Uncached ordering is **established** (R10000 manual). The wired page's I/O attribute and cache algorithm are **observed** on the model.
- **What a real machine may do differently:** this is the most likely single difference in the IP27 design. If the hardware keeps doublewords, the default swap corrupts every Hub read: masks, pending bits, Crossbow link status and the widget identity. The HAL's Crossbow search would then bug-check, or fail more quietly. The KX window and the wired page's I/O attribute and cache algorithm are checked only on QEMU, so a real board may reach the same register by another path. The test below reads through both paths.
- **Test (proposal, H0, read-only).** Read `IIO_SCRATCH_REG0` (`+0x400150`, one doubleword) with the default swap, and once through the KX window. The reference is the word's value as the stock PROM reads it big-endian, which the H1 transcript or the probe records. The byte order is the one whose reading equals that reference. The model's value, `0x0000000100800000`, reversed is `0x0000800001000000`, so a board reading that matches neither is inconclusive. The designs record no read side effect for this word, and the chips page is checked before the read. Do not read interrupt, pending or link-status registers in this test.

### F7. Device access through the Bridge: B1 natural lanes, B2 configuration, B3 master DMA

- **Relied on by:** every stock PCI driver (B1), `ConfigLane` (B2) and the IOC3 and ISP queues (B3) ([origint section 2](../designs/origint-nt-platform.md)).
- **Rating:** B1 **inferred**, from OCR of the Bridge specification's tables 89 to 96, not cross-checked against page images. B2 **approximation** (the specification does not say whether configuration cycles follow `SYS_END`). B3 **inferred**. B4 **observed** on the model: `SYS_END` clears through a big-endian read-modify-write. B5 **approximation**. B6 **observed** declarations in the QEMU source. B7 **inferred**.
- **What a real machine may do differently:** a wrong lane corrupts every 8, 16 and 32-bit device access, most likely as wrong data rather than a clean failure. The Bridge specification is the reference, and it was read from OCR.
- **Test (proposal, H0, read-only).** Read the configuration identity dwords through `ConfigLane`, 32-bit reads only. For the fitted QLogic ISP1040 the stock driver's PCI ID is `1077:1020`, **observed** from the driver's strings ([origint section 5.1](../designs/origint-nt-platform.md)). A byte-swapped word shows the wrong lane. Config reads only, no BAR writes.

### F8. IOC3: register layouts, the serial path, the keyboard, the Ethernet station address

- **Relied on by:** the polled serial driver (`ioc3ser`, [origint section 5.3](../designs/origint-nt-platform.md)), the keyboard and mouse port (`ioc3kbd`, section 5.2) and the Ethernet MAC (`ioc3net`, section 5.4).
- **Rating:** the register layouts are a **software expectation** (chips' IOC3 page, Linux `ioc3.c`, OpenBSD `iec(4)`). The 16550 at byte stride 1 is a **software expectation** (origint section 5.3). Whether PIO interrupts use `SIO_IR` bits 6 and 15 or only the SuperIO pin is **unknown**. The Ethernet driver is **observed** on the model. The station address comes from a registry value, because the one-wire part is not read ([origint section 5.4](../designs/origint-nt-platform.md)).
- **What a real machine may do differently:** a real board has its own station address in the one-wire part, which the driver does not read, so the registry value and the card's address can differ. The serial interrupt path may need the SuperIO pin. The polled driver avoids that question for now.
- **Tests (proposal, H3).** Serial: a 4 KiB file each way at 9600 and 115200, compared with `fc`, over a null-modem cable to a spare host. The same check already runs on the model. Ethernet: ten pings each way on a private segment. The Ethernet row needs its rerun first, since it rests on a 2026-11-24 run made before the stage's flash image changed. The serial row has a kept log from 2026-11-25 ([features by machine, Origin 200](../status/features.md)).

### F9. SCSI: the stock `ql10wnt.sys` and its ISP1040 RISC firmware

- **Relied on by:** every desktop check reads its disk through this driver ([origint section 5.1](../designs/origint-nt-platform.md)).
- **Rating:** the driver's imports, its PCI ID and its 16-bit port accesses through `ScsiPortReadPortUshort` are **observed** in the shipped binary and the review's disassembly. The model accepts the RISC firmware download and never executes it, **observed**. No rating for the ISP1040 chip is in the designs, and no ISP1040 data sheet is held.
- **What a real machine may do differently:** the RISC code runs on silicon, which the model never does. The 16-bit port accesses depend on B1 in I/O mode and on B3 ([origint section 5.1](../designs/origint-nt-platform.md)). If the driver issues a SCSI bus reset at start-up, it reaches every target on that bus. The designs do not say whether it does.
- **Test (proposal, H3).** INQUIRY and READ CAPACITY on each target, then a read of sector 0 on a spare test disk. Read only. The adapter's bus carries only the test targets. The boot disk is never written, and no write runs on any disk in this check.

### F10. The RAD4 is a framebuffer, and its board is not identified

- **Relied on by:** `rad4.sys` under the stock `framebuf.dll` on the Origin 200, and the Origin 2000's RAD4-KM on the XIO PCI carrier ([origint section 5.5](../designs/origint-nt-platform.md); [graphics-rad4 section 1](../designs/graphics-rad4.md)).
- **Rating:** the PLX 9060-compatible bus interface and the IBM RGB561-compatible RAMDAC are **established** (their data sheets). That the board is a frame buffer with no drawing engine is **observed** (a software read). Whether another chip draws is **unknown**: no photograph, schematic or parts list exists. The timing bank depths and what the bits mean electrically are **unknown**. The mode values come from the psitech repository's reading of PsiTech's IRIX driver ([graphics-rad4 section 1](../designs/graphics-rad4.md)).
- **What a real machine may do differently:** the 13 modes the miniport offers were run only on QEMU. A real monitor may not sync to a mode, and a mode outside a CRT's range can damage it.
- **Test (proposal, H3).** Read the PLX configuration identity and the BAR sizes, read only. Then show one static screen in one mode from the miniport's list, on a monitor whose manual gives its horizontal and vertical range, with the mode chosen inside that range.
- **Origin 2000 carrier.** The RAD4-KM sits behind the carrier's Bridge at widget 12 ([D-0008](../decisions/D-0008-origin-2000-display-and-input.md)), served by the HAL as PCI bus 1, which is **derived** and not run ([origint section 4.10 and its wired table](../designs/origint-nt-platform.md)). The carrier's add-in IOC3 stops with STOP `0x2E` in `ioc3kbd.sys` on the model, and its cause is not found ([features by machine, sound](../status/features.md)). The carrier's config and Bridge identity reads go first, read only.

### F11. The RAD1 sound board

- **Relied on by:** the Origin 200's PCI Digital Audio Board and the Origin 2000's MediaIO ([audio section 6](../designs/audio.md)).
- **Rating:** the PCI identity is **established** from the driver code and **observed** in captures. A public Linux RAD1 driver exists and was never merged, **observed** (cited by chips). The clock generator and status control words are **unknown** ([audio section 6](../designs/audio.md)).
- **What a real machine may do differently:** the check counts the samples the emulated codec received. Nothing has measured analogue output on a real board.
- **Test (proposal, H3).** Play a known WAV at a low volume into a line input of a spare recorder, and compare the recording with the source. The volume stays low for the first run.

### F12. Multiprocessor start on the IP27

- **Relied on by:** NT's start of the second processor through the restart blocks, and the IPIs that wake it ([origint section 4.11](../designs/origint-nt-platform.md)). The shim parks CPU B on its block and leaves `PI_CPU_ENABLE_B` alone.
- **Rating:** the restart-block protocol is **observed** (the NEC reading, [halr98b reading section 3.1](../research/halr98b-reading.md)). The CPU slice numbering is **observed** (spike). IPI levels 64 and 65 are a **software expectation** (Linux). NT's interlocked sequences may meet the rev 2.6 LL/SC erratum, which is **unknown** here ([origint section 4.11](../designs/origint-nt-platform.md)).
- **The model's STOP `0x3B`.** Under single-threaded QEMU, 29 of 32 two-processor boots on the Origin 200 stop with `0x3B` ([D-0029](../decisions/D-0029-multiprocessor-stop-3b.md)). The decision names a root cause, a NULL read in `win32k.sys` while winlogon creates its desktop, and the decision records that the cause is unverified. The Origin 2000 two-node case shows the same stop, 5 of 6 single-threaded ([D-0029](../decisions/D-0029-multiprocessor-stop-3b.md), update 2026-11-28). Neither result is a hardware result.
- **What a real machine may do differently:** real processors race in real time, so the window may show on silicon or may not. The LL/SC erratum applies to a given processor revision, and the owner's CPU module revision is not recorded in the designs.
- **Tests (proposal, H5).** First, a read-only capture of the restart blocks' ready and start flags after the stock PROM has run. What the stock PROM leaves in the IP27 restart blocks is not recorded in the designs, so the capture answers it. Then the multiprocessor desktop check, repeated to the 64-of-64 bar the program sets, with STOP `0x3B` counted. A boot run needs the owner's agreement. The test disk is the only disk written.

### F13. The console in RAM across a Hub reset (the interim IP27 route only)

- **Relied on by:** the chain loader's interim route, where the console and the saved record cross the Hub's whole-node reset in RAM ([chain-load section 3.3](../designs/chain-load.md), divergence 3).
- **Rating:** **unknown** on hardware ([chain-load risk 3](../designs/chain-load.md)). The model keeps RAM. Which Hub registers a whole-node reset clears is **inferred** ([chain-load risk 4](../designs/chain-load.md)).
- **What a real machine may do differently:** RAM may not survive the reset. The compressed PROM removes this route, so the risk lasts only as long as the interim route does ([chain-load risk 15](../designs/chain-load.md)).
- **Test (proposal, before H2).** Write a marker in RAM, cause the Hub reset store, and read the marker back. The marker is in RAM only, and no disk is written in the test.

## 3. Assumptions on the IP35 (Origin 300 and Origin 350)

The IP35 family shares the Timekeeper ([os-type section 4](../designs/os-type.md)) and the mode-word question with the IP27. The IP35 differs in the PIC and XBridge byte rules, the Bedrock, and the headless hardware. [ip35-nt-platform](../designs/ip35-nt-platform.md) is the design of record for these.

### P1. The mode word and the IP35 record

- **Relied on by:** the same switch as F1. On the IP35 the word lives in the configuration record at flash `0x60`, with the word at `0x64` ([ip35-nt-platform section 2.1](../designs/ip35-nt-platform.md)).
- **Rating:** the PROM loads the word from `0x64` and compares it, **established** within the PROM's addresses ([feasibility note section 1.2](../research/ip35-feasibility.md)). The home of the word and the only writers are **established** (PROM 6.210 and 6.211 read in full). That the Bedrock replays the word at a cold reset is **inferred**. No source held excludes a board strap ([ip35-nt-platform section 9, risk 1](../designs/ip35-nt-platform.md)). The IP35 part, two 8 MB parts by the patent and 16-bit, is **inferred**. The model's 128 sectors of 64 KiB per position are the model's layout, not a rating of the part ([chain-load section 3.3](../designs/chain-load.md)).
- **Model-only fact.** QEMU overwrites flash bytes `0x60` to `0xaf` of the IP35 image with its own configuration record at every start, except from a bound store on an Origin 350, Onyx 350 or Tezro profile (its manual page, `sgi-origami` `8d5905327e1`), so a little-endian IP35 PROM stops with `0xb4` at the mode-word check ([program plan section 3.3, outside blockers](../plans/program.md#33-ip35-origin-300-origin-350-fuel-tezro-onyx-350)). This is a model limit, not a hardware fact, and it is why the IP35 waits on a QEMU change.
- **If the bits are strapped,** the stock PROM reports `0xb4` and disables the processor. A little-endian start is then impossible without a little-endian PROM of our own ([ip35-nt-platform section 2.1](../designs/ip35-nt-platform.md)).
- **Test (proposal, H0 then H2).** The same as F1. The IP35 keeps a stock sector copy in its flash tail and on disk. A restore from either copy follows a finished switch. Neither recovers an interrupted erase ([chain-load rule 7](../designs/chain-load.md)), so an external programmer must be in hand.

### P2. XBridge and PIC byte placement (rule R)

- **Relied on by:** every PIC-attached device: the BCM5701 on the Origin 350, the IOC4 serial and PS/2, the ISP on the option card, and the DMA descriptors of each ([ip35-nt-platform sections 2.2 and 2.3](../designs/ip35-nt-platform.md)).
- **Rating:** X1 (`SYS_END` at bit 9, reset value 1) **established**. X2 (natural lanes with `SYS_END` clear and swapping off) **established** for Tables 125 to 127. X3 **established**. X4 (configuration cycles) **unknown**. X5 (64-bit slot DMA placement) **unknown**. X6 **inferred**. X7 **observed** on the Bridge. The PIC's byte rule, rule R, is **inferred**, and QEMU's PIC is an **approximation** that stores bit 9 and ignores it ([ip35-nt-platform section 2.3](../designs/ip35-nt-platform.md)).
- **What a real machine may do differently:** rule R may be wrong for DMA and for configuration cycles. The design itself says no PIC specification is held ([ip35-nt-platform section 2.3](../designs/ip35-nt-platform.md)).
- **Test (proposal, H0, read-only).** Read the PIC's Control register and its bit 9 after the stock PROM's start, and compare with the value the PROM stored. The design rates the register's name established and its sense inferred ([ip35-nt-platform section 2.3](../designs/ip35-nt-platform.md)). Configuration reads are 32-bit only, as the HAL does them ([ip35-nt-platform section 2.3](../designs/ip35-nt-platform.md)). The IOC4 rows are tested at H3 by the serial transfer of P7 on the Origin 350, whose console is IOC4 UART 0 ([ip35-nt-platform section 8, test 8](../designs/ip35-nt-platform.md)).

### P3. Bedrock register access

- **Relied on by:** every Bedrock access. The HAL swaps through `BedrockRegSwap`, default on ([ip35-nt-platform section 2.4](../designs/ip35-nt-platform.md)).
- **Rating:** the model gives a byte-reversed doubleword, **observed**. Hardware probably carries a doubleword unchanged, **inferred** from the R10000 manual. Whether the Bedrock or the crossbar has a host byte-order control is **established** as absent for the names searched, and **unknown** otherwise ([ip35-nt-platform section 2.1](../designs/ip35-nt-platform.md), RE-1).
- **Test (proposal, H0, read-only).** The same reference check as F6, on a Bedrock doubleword. The designs record no full value for the Bedrock's identity word, so the register is chosen from the chips page and waits on a fact request (section 6). The Bridge side of the order is tested in F7, with the IOC3's configuration dword `0x000310a9` ([ip35-nt-platform section 8, test 4](../designs/ip35-nt-platform.md)). Read only, and no interrupt or pending register.

### P4. The BCM5701 on the Origin 350

- **Relied on by:** the Origin 350's network check, which passes on the model ([features by machine, Origin 350](../status/features.md)).
- **Rating:** the provenance page cites Broadcom's *BCM57XX Host Programmer Interface Specification* (57XX-PG105-R) for the 32-bit word swap ([provenance](../provenance.md)). The design records the 5701's internal 64-bit big-endian order as established for 32-bit phases only ([ip35-nt-platform section 2.3](../designs/ip35-nt-platform.md)).
- **What a real machine may do differently:** 64-bit data phases under a swapper or `SYS_END` are **unknown**, and the rings and descriptors a device moves as doublewords depend on them ([ip35-nt-platform section 2.3](../designs/ip35-nt-platform.md)).
- **Test (proposal, H3).** Ten pings each way and a checksummed file copy over the link, on a private segment.

### P5. The ISP option card in head E

- **Relied on by:** the Origin 300's disk, which is an ISP1040 option card in head E ([features by machine, Origin 300](../status/features.md)).
- **Rating:** the option-slot interrupt change is modelled by QEMU commit `2b494d60f2a`, landed on `sgi-origami` (the design's record of it). The real slot routing is **unknown**. The designs hold no PIC specification that settles it ([ip35-nt-platform section 2.3](../designs/ip35-nt-platform.md)).
- **Test (proposal, H3).** The F9 test on the Origin 300's card: INQUIRY, READ CAPACITY and one read of sector 0, read only.

### P6. Memory on the IP35 machines

- **Relied on by:** the Origin 350 and Tezro memory rows ([program plan, item E1](../plans/program.md#33-ip35-origin-300-origin-350-fuel-tezro-onyx-350)). The banner shows one 256 MB bank where the model's configuration has more memory.
- **Rating:** the model's bank configuration is **observed**. The real DIMM layout and the Bedrock's bank reads are **unknown** in the designs.
- **Test (proposal, H0, read-only).** The memory configuration read from the Bedrock's window, with the banner's count compared with what the board holds. Read only.

### P7. Headless operation and the serial console

- **Relied on by:** the Origin 300 and Origin 350 have no display head in the product, and VGA is a test fixture only ([program plan section 1, what each machine must show](../plans/program.md#what-each-machine-must-show)).
- **What a real machine may do differently:** nothing is shown on a monitor, so every check reads its result from the serial line. The serial path is the one F8 tests.
- **Test (proposal, H3).** The serial transfer of F8 on the IP35 machine's serial port, with the same comparison.

### P8. Four processors

- **Relied on by:** the Tezro and Onyx 350 four-processor rows ([program plan, item E8](../plans/program.md#33-ip35-origin-300-origin-350-fuel-tezro-onyx-350)), and the Origin 350's multiprocessor cell, which rests on the IP35 design's SMP stage ([ip35-nt-platform section 4.8](../designs/ip35-nt-platform.md)).
- **Rating:** what the stock PROM leaves in the restart blocks on the PIC machines is **unknown** ([program plan, unknowns](../plans/program.md#unknowns-that-are-not-the-owners)). The Origin 350's cell takes its rating from the IP35 design's section.
- **Test (proposal, H5).** The F12 capture on the IP35's restart blocks, then the four-processor desktop check with the STOP count.

### P9. The ISP12160 on the Origin 350's IO9

- **Relied on by:** the Origin 350's onboard SCSI, through the IO9's ISP12160 ([ip35-nt-platform section 9, risk 7](../designs/ip35-nt-platform.md)).
- **Rating:** the microcode choice is settled by the owner (the design's decision 3). That the public build runs on silicon is **expected**, not observed.
- **What a real machine may do differently:** QLogic's public image is a later build than IRIX's and has not run on an IO9's chip. The miniport works on the model whatever the image.
- **Test (proposal, H3).** The F9 test on the IO9's chip: INQUIRY, READ CAPACITY and one read of sector 0 on a spare test disk. Read only.

### P10. The HAL's generic kernel path on R14000 and R16000

- **Relied on by:** FrameMask, the exception-table slot and the sign extension in `KeFillEntryTb` on the IP35 processors ([ip35-nt-platform section 9, risk 4](../designs/ip35-nt-platform.md)).
- **Rating:** **unknown**. The fact the design asks for, the R14000 and R16000 documentation, is not held.
- **What a real machine may do differently:** a wrong physical address or a mishandled exception on the first silicon run.
- **Test (proposal, H3).** The first boot on the board, which shows a wrong address or an exception at the HAL's banner. No separate read is proposed.

### P11. The Bedrock entry widget on a real Origin 350

- **Relied on by:** interrupts and DMA aimed at the widget the HAL derives for the Bedrock ([ip35-nt-platform section 9, risk 8](../designs/ip35-nt-platform.md)).
- **Rating:** **unknown** on hardware.
- **What a real machine may do differently:** the derived widget may not be the one the board uses, so interrupts and DMA go to the wrong place.
- **Test (proposal, H3, read-only).** Compare the widget the HAL reports with the board's inventory, which is a fact request (section 6).

## 4. Route per family

- **Origin 200 (IP27, one node, up to two processors).** H0 on F1, F2, F4, F5, F6 and F7's config read. Then H1 to the menu, then H2 with an external programmer in hand, since a one-node erase has no software recovery. Then H3 with the RAD4 (F10), the ISP1040 (F9), IOC3 (F8), and H5 for two processors (F12).
- **Origin 2000 (IP27, one to two nodes, up to two processors each).** The two-node machine is the natural first flash write, because node 1 can be reflashed from node 0 (F1). The head the program requires for this machine is the IMPACT SI, which the designs cover in [graphics-mgras](../designs/graphics-mgras.md) and which is outside this page, except that its assumptions wait on requests I1, I2, I6 and I7 ([program plan, graphics heads](../plans/program.md#graphics-heads)). The RAD4-KM and the carrier are F10. The carrier's add-in IOC3 and its STOP `0x2E` are unresolved on the model.
- **Origin 300 (IP35, two to four processors, headless).** H0 on the Timekeeper and the record (P1, F4, F5). H2 with both stock copies saved and an external programmer in hand, since the copies do not recover an interrupted erase. Then H3 on the PIC devices (P2, P4, P5), serial (P7), and H5 (P8).
- **Origin 350 (IP35, four processors, headless).** The same as the Origin 300, plus the BCM5701 (P4) and the memory read (P6). The IP35 design says the owner's Origin 350 is out of reach until its section 2.1, the mode-word question, is settled ([ip35-nt-platform section 2.3](../designs/ip35-nt-platform.md)).

Recommended order (proposal, for the owner to decide): H0 on whichever machine the owner can open first. The first flash write, H2, waits on the owner's choice of machine, because F1 is the same question on every Origin. The two-node Origin 2000 is the only machine in the designs whose interrupted erase can be recovered in software, by reflashing from the other node ([chain-load rule 7](../designs/chain-load.md)).

## 5. The question that gates every route

F1 and P1 are one question: does the hardware replay the flash mode word at a cold reset, or is a strap driving it? The chain loader, the os_type flip and the rebuilt PROM's little-endian half all need the answer. No source held settles it ([ip35-nt-platform section 9, risk 1](../designs/ip35-nt-platform.md); [authentic-firmware section 3.4](../designs/authentic-firmware.md)). A cold reset with a changed word settles it, and that is H2. Short of H2, only a specification answers it, so the first step is a specification request (section 6).

## 6. Fact requests

- The Hub specification, or a Hub register reference: whether a little-endian CPU's 64-bit register reads keep the doubleword's value. Needed for F6 and the `HubRegSwap` default.
- The Hub and node-board reset specification: which reset replays the flash mode word, and whether a board strap can drive it instead. Needed for F1, P1 and section 5.
- Page images of the Bridge specification's tables 89 to 96 and appendix A.2, to replace the OCR basis of B1 and B3. Needed for F5 and F7.
- The flash part's data sheet, from a fitted board: erase unit, erase and program times, command set. Needed for F2.
- The Timekeeper part and size on the Origin 200 and 2000 base I/O board and on the IO8, IO9 and Fuel boards. Needed for F4 and P6.
- An installed IRIX 6.5 disk for an Origin 200 or Origin 300, to run IRIX's writes against the `os_type` byte. Needed for F4 ([os-type section 10, item 3](../designs/os-type.md)).
- The R10000 errata sheets for the processor revisions in the owner's CPU modules, including the rev 2.6 LL/SC erratum. Needed for F12.
- The PIC specification, or the Bedrock's host byte-order control if one exists (RE-1). Needed for P2 and P3.
- The XBridge tables 117, 120 to 123 and 128 to 132, as images. Needed for X4 and X5 in P2.
- The QLogic ISP1040 data sheet. Needed to rate F9 beyond the driver's reading.
- PsiTech's board documentation for the RAD4's timing bank depths, and the RGB561 wiring of the overlay bits. Needed for F10.
- The IOC3 one-wire part's read procedure, to replace the registry station address in F8.
- The owner's machine inventory: nodes, processors, CPU module revisions, flash part, Timekeeper size, battery state, and the cards fitted. Needed to choose the first machine in section 4.
- The owner's agreement to each H-step on a named machine, one proposal at a time, as the program requires.

## 7. What is left

- Every test here is a proposal. None has run, and none is agreed.
- The Origin 200 network row rests on a 2026-11-24 run made before the stage's flash image changed. It needs a rerun on the emulator before F8 is treated as shown ([features by machine, Origin 200](../status/features.md)).
- The IP27 flash part is rated established in its 1 MiB, 16-sector form. Its erase unit and timing are unknown, and a data sheet from a fitted board settles them (F2). The IP35 part's geometry is inferred (P1).
- The IP27 mode-word question and the IP35's are one question (section 5). Nothing in this page closes it.
- The IMPACT head and the InfiniteReality head are outside this page.
- Nothing in this study re-reads the chips or psitech pages. It cites them as the designs cite them.

## 8. Sources

Designs: [os-type](../designs/os-type.md), [origint-nt-platform](../designs/origint-nt-platform.md), [ip35-nt-platform](../designs/ip35-nt-platform.md), [chain-load](../designs/chain-load.md), [authentic-firmware](../designs/authentic-firmware.md), [graphics-rad4](../designs/graphics-rad4.md), [graphics-mgras](../designs/graphics-mgras.md), [audio](../designs/audio.md).

Decisions: [D-0008](../decisions/D-0008-origin-2000-display-and-input.md), [D-0025](../decisions/D-0025-origin-latch-modelled-as-replay.md), [D-0029](../decisions/D-0029-multiprocessor-stop-3b.md), [D-0039](../decisions/D-0039-os-type.md).

Notebooks: [origint](../notebooks/origint.md), 2026-12-04 entries for the os_type byte and the lane fix, and [ip35](../notebooks/ip35.md), 2026-12-04 entries for the Origin 300 byte.

Status: [features by machine](../status/features.md), its Origin rows.

Plan: [program](../plans/program.md), [section 1](../plans/program.md#1-when-a-machine-is-done), [section 3](../plans/program.md#3-families), [graphics heads](../plans/program.md#graphics-heads) and the [unknowns](../plans/program.md#unknowns-that-are-not-the-owners).

Research: [halr98b reading](../research/halr98b-reading.md) (section 3.1), [provenance](../provenance.md).

Reverse-engineering repositories, as the designs cite them: chips (`prom-environment`, its IOC3 page, `devices/bcm5701`, `platforms/ip35/reset-mode-bits.md`, `devices/pic`), psitech (`kernel-driver.md`). The Bridge and XBridge specifications are cited as the designs cite them.
