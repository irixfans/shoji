# Sherpa: the NT 4.0 platform layer for SGI's Everest machines (Challenge, Onyx)

Status: design, nothing built, nothing run, unreviewed. On hold (owner, 2026-11-27): reverse engineering and design only, no implementation. "Sherpa" is a working name for the Everest family (the HAL, the firmware stage and the drivers); naming goes to the owner. This is the thinnest-grounded port in the program: no emulator models any of these machines, no public driver exists for them, and the CPU board's own reset PROM is not held. The page says what we know, what each route would need, and the smallest proofs that cost little.

The Crimson (IP17) is not an Everest machine and has its own design: [crimson-nt-platform](crimson-nt-platform.md).

Ratings are the six of QEMU's SGI manual pages: **established** (a published specification or manual states it, or a shipped binary shows it directly), **observed** (a shipped binary, capture or run shows it), **software expectation** (a public driver or shipped code assumes it), **inferred**, **approximation** (a stated model choice) and **unknown**. Choices carry no rating. Every hardware statement below rests on documents, shipped binaries and chips pages. Nothing was measured on a machine, and the owner holds none of these machines.

Sources:

- "chips" is the chips repository at `92a0517c` (`origin/main` when read; the names reference is at `cf5a54b6` or later): `platforms/everest/prom-software.md` (the IO4 PROM monitor 4.21, three CPU builds), `software/firmware/everest-prom-payloads.md` (the IO4 flash container), `software/firmware/byte-order.md`, `references/sgi-codenames.md`, `references/indigo-challenge-era-holdings.md` and the `questions/` pages for the PROM readings (the Crimson's is cited in its design).
- "Guide" is the POWER Onyx and Onyx Rackmount Owner's Guide, 007-1736-060, in the Library (`techpubs`, PDF pages 22 to 28), published by SGI.
- "Monitor" is the IO4 PROM monitor, version 4.21, in its IP19, IP21 and IP25 builds, as the chips page reads them.
- "Requirements" is [the NT 4.0 MIPS requirements note](../research/nt4-mips-requirements.md); the other designs are linked where used.
- QEMU is the `sgi-origami` branch at `ef0dfe233d2` and iris is `main` at `19e35da33`, both read with `git grep`, not run.

Nothing here comes from IRIX source, leaked Windows source or the Windows Research Kernel, none of which was opened. chips pages that rest on firmware source are cited only for the fact, in our words, and marked software expectation.

## 1. Verdict and shape

**Plausible on the NT side, unproven on the hardware side.** NT's needs are small and the Everest monitor already meets most of them in big-endian form. What is missing is the hardware knowledge to do three things: put the CPUs in little-endian, reach the I/O board's devices and take its interrupts. Each of those rests on documents we do not hold.

| Question | Answer | Rating |
|---|---|---|
| Can NT's loader run on the machine's firmware memory map? | Yes in shape: the monitor builds an ARC parameter block at `0x1000`, calls `0x4000` to `0x15fffff` free (6 MiB is inside) and assumes RAM at physical 0 | established (Monitor listings) |
| Can the stock firmware start a little-endian CPU? | The Crimson PROM does by design. The Challenge and Onyx CPU PROM is not held; chips records, from firmware source only, that it keeps a stored byte-order preference and resets the machine to apply it | Crimson: established for the code. Everest: software expectation |
| Can the stock monitor itself run little-endian? | No: every shipped monitor payload is big-endian code | established (chips, payloads page) |
| Where is the byte-order latch? | Unknown on every board in the family | unknown (section 2) |
| Is there a public driver or header for the bus, the IO4 or the CPU board? | No. Neither Linux nor NetBSD supports Everest, so the facts must come from our own reverse engineering | established (chips Monitor page) |
| Does an emulator exist? | No, in QEMU or iris | observed (section 7) |

So Sherpa is bounded by reverse engineering and by emulator work, not by NT mechanics. The program order that follows is: ask for the missing facts (section 8.2), build a model that runs the stock monitor to its prompt, then bring up NT behind the bring-up tool on that model, then the route through real firmware.

What carries over from the other ports is the shape, not code: the ARC library, the HAL skeleton, the loops and install-image builder are reused; the register layer is new for every device.

## 2. The machines

| Machine | Board, codename | CPU | I/O and bus | NT 4.0 | Rating, source |
|---|---|---|---|---|---|
| Challenge L and XL, Onyx deskside and rack | IP19, "Everest" | R4400, two or four per board | EBus, IO4 (POWERChannel 2), MC3 memory | Target, **first** | Guide for the counts: established |
| POWER Challenge, POWER Onyx | IP21, "Everest" | R8000 | EBus | **Excluded** | see below |
| Challenge and Onyx with R10000 | IP25, "Shiva" (unsure) | R10000, one, two or four per board | EBus, IO4, MC3 | Target, **third** | Guide for the counts: established; the codename rests on one source |

Not in this family: Challenge S and M are the Indy and Indigo2 boards (IP24, IP22), covered by [windy](windy-nt-platform.md). Onyx2 and Origin are IP27, covered by [origint](origint-nt-platform.md).

**Why IP21 is excluded.** NT 4.0 has no R8000 support. The shipped kernel branches on PRId only for the R10000 and early R4000 (Requirements section 1.1), so an R8000 would take the generic R4000 path. The R8000 (TFP) has its own cache, floating-point and TLB arrangement and the held R8000 manual and paper are the places to check; none was read for this design. Excluded by the owner's scope, and by architecture as **inferred**. The IP21 Monitor build is read and listed beside the others only because the three builds share a handoff contract.

**What the CPU boards look like to software.** IP19 has "sliced" logic: each processor has its own support logic and the boards share only the bus interface (a set of five ASICs, four data and one address). IP25 uses a 3.3 V R10000 per slice with a second-level cache (Guide, established). The Monitor numbers 16 slots with 2 KiB configuration blocks each, and a processor identifies itself by reading its slot and slice from a CPU-local register (section 4, established).

## 3. Byte order

NT needs the CPU little-endian at reset and the running kernel cannot change it ([architecture section 4](../architecture.md#4-byte-order-per-machine)). Where the latch is, and whether software can write it, decides the route.

| Board | What the stock software shows | Rating |
|---|---|---|
| IP19, R4400 | The Monitor reads Config bit 15 once and, when it is clear, stores the inverse into slot-block offset `0x70` of the IO4 during the IA register test. It never writes Config | established for the code; that the register is an IO4 little-endian flag: inferred from the polarity |
| | CPU PROM source, as chips records it, keeps one bit of the system EAROM as the preferred order. At start-up the master announces "Big endian" or "little endian", tells the slave processors, and resets the whole machine if any processor reports it changed order or repaired its EAROM. A diagnostic command writes the bit and counts the writes | software expectation (source only; the shipped payloads were not read for it, and the CPU board's reset PROM is not held) |
| | So each slice has a writable mode store, as the Indigo's CPU board has an EEPROM the MC reads | inferred from the line above; unknown for the hardware |
| IP25, R10000 | The R10000 takes 25 mode bits from `SysAD[24:0]` during reset, bit 15 being the memory endianness, and copies them into Config. Who drives them on this board is not in any held page. The same CPU PROM source covers IP25 | the chip's rule: established (R10000 manual v2.0 section 8.5, as [o2-mode-bits-sdz-mods](../research/o2-mode-bits-sdz-mods.md) cites it); the board: unknown |
| Monitor payloads, all three CPUs | Big-endian code, banner `IO4 PROM Monitor ... (BE)`. Nothing in them refuses to run little-endian, and nothing in them changes the order | established |
| The IO4 side | The IA/ID ASICs take an endian setting from the same code that reads Config. Which way round was not settled | software expectation (source only) |

What follows from this:

1. **Challenge and Onyx need the CPU board's reset PROM and its mode store, and we hold neither.** Everything in section 5 for those machines waits on request S-1.
2. **The IO4 has a little-endian mode** (inferred). The design assumes the I/O side follows the CPU the way the Bridge does on the Origin, with unknown lane rules. The Indy's lesson stands: write the HAL for byte accesses on every 8-bit register and treat wide-register behaviour as unknown until a model or a capture says otherwise ([windy section 3](windy-nt-platform.md#3-byte-order-and-ip22hw)).

## 4. The machine as NT sees it

### 4.1 The Everest bus and the IO4

Everything here is the Monitor's reading unless a row says Guide.

| Piece | What we know | Rating |
|---|---|---|
| Ebus | 40-bit address bus, 256-bit data bus; CPU boards, MC3 memory boards and IO4 boards plug into it | established (Guide, figure labels) |
| Slot blocks | 16 slots of 2 KiB each at physical `0x18008000 + slot * 0x800`; per-slice words at `slice * 0x200 + 0xa8` | established as arithmetic; field decode unknown |
| CPU-local block | Physical `0x18000000`. `+0x08` bits 5 to 2 slot and 1 to 0 slice. `+0x400` and `+0x408` status and data of a system-controller port (the Monitor sends serial-number requests through it and can use it as its console). `+0x20000` a free-running counter. Many other offsets read or written, roles unknown | established for the accesses; the counter and the controller roles inferred |
| IO4 adapter windows | Physical `0x10000000 + slot * 0x80000 + ioa * 0x10000` on IP19, adapters 1 to 7 of 64 KiB. IP21 and IP25 use `0x400000000` as the base but keep the CPU-local block at `0x18000000` (IP21: `0x418000000`). Why the two differ: unknown | established as arithmetic; the reason unknown |
| Adapter types | `0x0e` EPC, `0x0d` "S1" and `0x1d` "SCIP" (both SCSI), `0x0f` "F" (the VME interface chip), `0x2b` counted and unnamed | established as the Monitor's table; chip roles inferred from its strings |
| IO4 contents | Ibus 64 bits wide, 320 MB/s; IA and ID ASICs between it and the Ebus; two 16-bit SCSI-3 controllers; AUI Ethernet 10 Mb/s; a DMA parallel port; three RS-232 and one RS-422 serial ports; keyboard, mouse and video-port interfaces; two Flat Cable Interfaces (FCIs), which the first IO4 uses for the VME adapter (VCAM); room for mezzanine boards, including a SCSI mezzanine of three more controllers | established (Guide) |
| IA and ID | Do virtual-to-physical mapping for DMA and keep cache coherence between the Ebus and the I/O subsystem. Register layout unknown | established as a description; registers unknown |
| EPC | The console and NVRAM window. NVRAM is a paged 4 KiB RAM: 32 data bytes at `+0x3007 + n*8` and a page register at `+0x3107`. Three groups of four registers at `+0x4007`, `+0x5007`, `+0x6007` look like serial register banks (console: poll bit 2 of `+0x600f`, write `+0x601f`). Ethernet, parallel port and address PROM not decoded | established for the offsets; "Zilog-style serial controller" inferred |
| Which slot holds the IO4 | The Guide places the first IO4 in slot 15. The Monitor scans slots 15 down to 0 but forms its console and NVRAM address from a constant that is the slot 1 window plus an adapter number left by an earlier stage | the two statements are not reconciled: unknown |
| Memory | MC3 boards: 32 SIMM slots, 16 or 64 MB SIMMs, 2 GB at most per board, up to eight-way interleave. The Monitor names eight banks A to H and prints each bank's interleave position, factor and size. It does not program MC3 in the IP19 build; it consumes a size and bank table an earlier stage left | Guide established; the Monitor's reading inferred for IP19, not scanned for IP21 and IP25 |
| SCSI controller part | hinv prints "SCIP/WD33C95A". Whether the WD33C93 command layer of [windy](windy-nt-platform.md#51-scsi) applies is unknown until its data sheet is read; the Library search for it found nothing | Names: established as a name; applicability unknown |
| Interrupts | Nothing decoded. The Names reference lists "EBUS" as the interrupt bus, from a directory name only | unknown |

**RAM and I/O can overlap on paper.** The Monitor describes free memory from `0x2000000` for the system's page count minus 8192, capped at 100,000 pages, so the highest address it ever describes is `0x1a6a0000`. That range runs across the IP19 IO4 windows at `0x10000000` and the CPU-local block at `0x18000000`. A machine with more than about 256 MiB would have RAM described over the IO4 windows, so either the cap is only a software limit and the real map puts RAM elsewhere, or I/O decodes differently (inferred; the arithmetic is established). Where RAM stops and I/O begins on IP19, and whether memory above it is reachable through the 36-bit physical address the R4000 family has, decides how much RAM NT can use. It is request S-3.

### 4.2 What NT's loader and kernel ask of it

From the Requirements note, observed in the shipped binaries: little-endian kernel with 32-bit addresses, RAM at physical page 0, `osloader` linked at `0x80600000` (a free block at 6 MiB), every loader-allocated structure below 512 MiB, a 36-bit physical address in a PTE, 14 ARC entry points for an NT boot (16 for text-mode setup), a configuration tree with a few mandatory cache entries, and plain loads and stores for every device register. The multiprocessor kernel `NTKRNLMP.EXE` is on the media, so the processor slices are usable in principle.

| Need | Everest | Rating |
|---|---|---|
| RAM at 0 and a free block at 6 MiB | The Monitor's descriptor list gives both, in big-endian structures | established |
| Loader structures below 512 MiB | The Monitor caps its descriptors at about 422.5 MiB | established |
| ARC calls, tree, memory list in little-endian | Not provided: the Monitor builds them big-endian. The ARC library has to build them | established |
| Device registers by plain access | IP19 IO4 windows and the CPU-local block are inside KSEG1's 512 MiB, so no TLB entries are needed on IP19. IP21-style `0x4...` windows are above it and need TLB or XKPHYS mapping on IP25 | established for the addresses; the IP25 mapping rule is inferred |
| A clock | CP0 Count and Compare per processor. The CPU-local counter is a possible cross-check | inferred; the Count rate is unknown |
| R4400 caches | Primary and secondary caches handled in the HAL, as the Indy's class B ([windy section 4.4](windy-nt-platform.md#44-caches)); sizes read from Config. The secondary cache size is unknown | inferred |
| R10000 | The kernel has an R10000 path (PRId implementation `0x09`) and NEC's shipped R10000 HAL is the worked example; [origint section 4.6](origint-nt-platform.md#46-r10000-caches) carries over | observed (Requirements) |

### 4.3 What carries over

| Piece | Source | Reuse |
|---|---|---|
| ARC library | The shared library ([authentic-firmware section 4](authentic-firmware.md#4-the-arc-library-and-the-bring-up-tool), crate `arcfw`, renamed from `ntarc`) | Linked in unchanged: the 14 entry points, the disk readers, the tree and memory-list builders, the environment store. New: a front-end that reads the Monitor's board and processor tables instead of probing |
| HAL skeleton | [windy](windy-nt-platform.md) and [origint](origint-nt-platform.md) | The 69 exports, IRQL tables, clock code, cache classes and restart. One image for IP19 and IP25 chosen at run time from PRId, as Windy's one image serves two boards |
| Chain loader patterns | [chain-load](chain-load.md) | The shim and dual-order block (Origin), the hook and EEPROM flip (Indy): see section 5 for which fits where |
| Multiprocessor start | [origint section 4.11](origint-nt-platform.md#411-smp-stage-3) | `HalStartNextProcessor` over restart blocks, as NEC's HAL does. The Everest launch mechanism is different (section 5.3) |
| Register layer, interrupts, DMA, SCSI, Ethernet, console | none | New. The console could follow the Zilog driver pattern if the EPC's bank is register-compatible |

## 5. Firmware

The owner's principle: SGI's PROM rebuilt one for one, then the little-endian build with the ARC library linked in ([authentic-firmware](authentic-firmware.md), [D-0031](../decisions/D-0031-two-firmwares-alpha-style.md)); until a rebuild is complete the working route is the stock PROM plus a chain loader. This family has an unusual starting point.

### 5.1 What the stock stack looks like

Three programs run in sequence on a Challenge or Onyx, from chips' reading:

1. **The CPU board's reset PROM.** Not held. Real console logs print "Downloading PROM code" and "Jumping into IO4 PROM", and neither string is in any held image, so it is the CPU board's own code (inferred). The Monitor calls three fixed offsets in it (`0xbfc00010`, `0xbfc00020`, `0xbfc00028`) to launch the other processors and to enter power-on diagnostics, and leaves the board table, processor table and size words in low memory for it. The CPU PROM source is said to be written for either byte order (software expectation, chips).
2. **The IO4 flash container**, which the reset PROM downloads. It is a header, a segment loader of 13 to 18 KiB with a menu (list, power-on diagnostic mode, reset, select slot, load and execute a segment, copy in a segment, jump), and compressed payloads for IP19 (id `0x105`), IP21 (`0x205`), IP25 (`0x405`) and, in the older builds, a RealityEngine2 graphics PROM. 1,035,936 bytes in the September 1996 image. Established (chips); the flash part's size is unknown.
3. **The IO4 PROM monitor**, payload of that container: a full ARC firmware with command monitor, diagnostics and boot. Big-endian only.

The container's segment loader picks the payload by CPU type, not by byte order (inferred from its CPU-name table; the selection code was not read). The IRIX `flash` tool has an Everest family (established, chips byte-order page), so a software flash write path exists.

### 5.2 Routes

**Challenge and Onyx, the Alpha-style fit.** SGI built the neutral start-up block already: the CPU board's reset PROM, if it really runs in both orders, plays the part of the dual-order boot block, and the IO4 flash container plays the part of the big-endian and little-endian firmwares. The shape that follows (all of it **inferred** until S-1 and S-9 are answered):

1. A big-endian shim, a volume-header program the stock Monitor boots as it boots `sash`, sets the stored byte-order preference by whatever mechanism the stock diagnostic command uses.
2. It writes a little-endian payload into the IO4 flash as a fifth segment, or in the IP19 or IP25 slot beside a copy of the stock payload, with the segment loader taught to pick it. The segment loader's own "load and execute a segment" and "jump" menu entries, and its "copy in a segment" entry, are a possible way to stage code without a flash write while proving (strings only; selection code unread).
3. It resets. The CPU PROM sees the little-endian preference and starts the processors little-endian, and the loader starts the little-endian payload.
4. The little-endian payload is the interim ARC stage, then the rebuilt IO4 monitor built little-endian with the ARC library, which is the final route.

The way back to IRIX is the same shim in reverse. The flash erase rules of [D-0032](../decisions/D-0032-flash-erase-safety.md) apply to the IO4 flash as they do to the Origin's. Room is the open question: if the part is 1 MiB, the stock 1996 image leaves about 12 KiB, which holds a stub and not a build; the final route would need compressed payloads, as the Origin 200 does ([ip27-compressed-prom](ip27-compressed-prom.md)). That is a **guess** from one file size.

**If the CPU PROM cannot do little-endian**, the fallback is a socketed ROM swap, which [D-0010](../decisions/D-0010-no-hardware-modification-amended.md) allows. It needs a replacement CPU boot ROM, written from the interface the Monitor expects: the `XFER` block at `0x400`, the board table (16 entries of 108 bytes at `0x2000`), the processor table (52 entries of 64 bytes at `0x3000`, tag `0xbaddeed2`), the size and flag words at `0x26d0` to `0x26dc`, and the three entry offsets above (all established as reads). It would also have to bring up MC3, the IA and ID and the slices, none of which is documented. Not a plan, a floor.

**The rebuild.** The IO4 monitor is held in three builds (IP19, IP21, IP25) and the container carries ELF payloads for IP21 and IP25 and for IP19 from the 1996 builds. The pipeline of [prom-rust-pipeline](prom-rust-pipeline.md) applies: the comparison runs against a stock run's device-request trace on a model that can run the Monitor. The CPU PROM is not held, so it cannot be rebuilt, and may not need to be.

### 5.3 Other processors and the environment

The Monitor starts processor `n` only when the processor table's entry has its tag and byte `+9` equals `n`; the launch address is a CPU PROM entry. So `HalStartNextProcessor` on Sherpa would write the restart block and use the same launch path, which needs S-10. The Monitor's NVRAM environment layout, serial number and Ethernet address placement are not traced; two checksums and a request byte at `0x31b` are known. NT's boot variables follow the Indy rule: their own store, seeded from the volume-header disk, the stock block read and never written.

## 6. Graphics, at the design level

Only the Onyx carries graphics. The Challenge is headless, which makes it the cheapest first target: the console is a serial port.

| Machine | Heads | Source and rating |
|---|---|---|
| Onyx rack and deskside | InfiniteReality (GE12 board with GE11 engines, DG4, up to four RM6 per pipe), RealityEngine2 (GE10, DG2, RM4 or RM5) and VTX (same board types, one subsystem). Up to three IR or RE2 pipes, no mixing, and IR is not supported on IP21. The first IO4's Flat Cable Interface is the GE12's host path | Guide: established |

- **InfiniteReality** is covered by the KONA reverse-engineering repository and by [graphics-kona](graphics-kona.md), which assumes an Origin host. Its host interface here is the IO4's FCI, not Crosstalk. The shipped X module for IP19 frames commands with the token in the store address, which the NT design does not use; the plain stream applies on the other hosts. How the FCI presents the FIFO page to the CPU is unknown, so the driver's lowest layer is new and the command layer is shared. Rated: established that IR exists on IP19 and IP25 hosts; the host interface unknown.
- **RealityEngine2 and VTX** have no reverse-engineering repository and no design in shoji. chips holds a GE10 firmware image whose board family is unconfirmed. Nothing to design from. Deferred.
- **Boot text** goes to the serial console first (the HAL's text on the EPC's serial bank), as the Indigo's HAL does. The `Head` trait of [hal-boot-display](hal-boot-display.md) takes a head only when its driver exists.

Per D-0033 and D-0036 every head gets its own display DLL and OpenGL ICD; for these machines that is a later program, behind IR and after the desktop.

## 7. Emulation

**None exists.** QEMU `sgi-origami` at `ef0dfe233d2` has `R4000` and `R10000` CPU models and no Everest, IP19, IO4 or MC3 source (one unrelated hit, an HP serial card). iris `main` at `19e35da33` has no Everest source either.

New model work, in the order it is needed. The project rule is that device models land in QEMU first, then iris.

| # | Model | What it must do | Why this order |
|---|---|---|---|
| 1 | IP19 machine, R4400 | R4000 core with R4400 PRId and caches, RAM from 0, KSEG windows, the CPU-local block (slice word at `+0x08`, system-controller port, counter), 16 slot blocks with the register writes the Monitor's IA test makes (five registers, indices 3, 4, 15, 16 and 17, masks `0x7fff`, `0xff`, `0xfffff`, `0xfffff` and `0x3`), the board table, processor table, size words and `XFER` block seeded by the machine in place of the unread CPU PROM | The stock Monitor runs on it |
| 2 | EPC | The console serial bank, the paged NVRAM with the Monitor's two checksums | The Monitor's console and environment |
| 3 | Monitor to its prompt | Each register the Monitor touches that the model lacks is logged, then answered from evidence or marked unknown | The trace is the work list |
| 4 | Little-endian restart for the bring-up stage | `x-cpu-byte-order`, as the Origin models use | Bring-up tool only, labelled, not a route |
| 5 | IA, interrupts, IPI | From S-3, S-4, S-5 | The clock and IRQL milestones |
| 6 | SCSI S1 or SCIP with a disk | From S-7 | Disk |
| 7 | Further slices | The launch path and restart blocks | Multiprocessor |
| 8 | IP25 board | R10000, `0x4...` windows | After IP19 |

Item 1's seeded tables are an **approximation**, because the real CPU PROM builds them from the hardware and we cannot read it. They are named as the stand-in in every result.

## 8. Order of work and the smallest first proofs

### 8.1 Proofs

| # | Name | Content | Acceptance on the model |
|---|---|---|---|
| 0 | Contract in our words | The Monitor's handoff contract (low-memory tables, the three CPU PROM entry offsets, the processor launch tag) as a spec under `docs/research/specs` | Reviewed against the chips page; no code |
| 1 | Machine and monitor | Model items 1 to 3 | The IP19 Monitor 4.21 reaches its banner and command prompt big-endian on the EPC console, and the list of registers it touched that were answered by a stub is committed |
| 2 | Hand-off and loader | The Everest front-end of the ARC stage with a RAM disk | Serial log shows `Config.BE` = 0, store and load at `0` and `0x600000`, every ARC call `osloader` makes succeeds and the kernel is entered |
| 3 | Banner | HAL phase 0 | One banner line on the EPC console: board type, slot, slice, CPU part from PRId |
| 4 | Clock | Count and Compare ticks, no I/O interrupts | Bug check `0x7B` reached with 100 ticks per second within 1 percent |
| 5 | Disk and desktop | Model items 5 and 6, SCSI miniport | NT boots from disk to the Win32 start-up, checked from the serial log |
| 6 | Two slices | Model item 7 | Both slices reach the scheduler |
| 7 | The route | Challenge: the shim and the IO4 flash segment | Needs the unknowns of S-1 and S-9 answered; not before |

The program's proof is a logged-in desktop with System Properties or winmsd. A headless Challenge or Onyx without graphics is accepted instead on a serial console plus a network logon (owner, 2026-11-27).

### 8.2 Requests to graphics-arch

Numbered S-1 to S-11. Each states what was already tried.

| # | Ask | Tried |
|---|---|---|
| S-1 | The byte-order source on IP19 and IP25 CPU boards: the reset PROM, the system EAROM preference and where the per-slice mode bits live | Monitor read for every Config access and store to `+0x70`; payloads page; the CPU PROM is not held |
| S-2 | Moved to the Crimson design as request C-1 ([crimson-nt-platform](crimson-nt-platform.md)). The number stays so the others do not move. | none |
| S-3 | Ebus and CC address decode: where RAM ends and I/O begins on IP19 and IP25, the `0x4...` windows | Monitor arithmetic |
| S-4 | Interrupt delivery and CPU-to-CPU interrupts: the CPU-local offsets `+0x100` to `+0x908`, the level a device interrupt arrives on | Monitor accesses listed |
| S-5 | IA and ID: the DMA map registers and the endian register at slot-block `+0x70` | IA test table |
| S-6 | EPC: serial banks, NVRAM layout (environment, serial number, Ethernet address), the Ethernet engine | Monitor console path |
| S-7 | S1 and SCIP: register set and DMA | Adapter type table |
| S-8 | MC3: bank encoding and how RAM at 0 is placed | Strings and bank records |
| S-9 | The IO4 flash write path the IRIX tool uses, the part and its size | Container read; the `flash` tool strings |
| S-10 | How the CPU PROM launches the other slices; the processor table's other fields | Entry offsets and the tag |
| S-11 | The FCI's host interface for InfiniteReality, and any RealityEngine2 or VTX material | KONA covers the board, not the IO4 side |

Cheaper evidence first: published console captures of Challenge and Onyx boots may show the CPU PROM's byte-order announcement and the container's menu. The Library's mail search was unreachable when this page was written, so none was searched.

### 8.3 Hardware

No hardware test is proposed. The owner's SGI machines are an Origin 350, an Octane2 and an O2. The one observation that would settle the most is a `printenv` and a power-on boot log from any Challenge or Onyx; getting one is a request to the owner, not a plan.

## 9. Questions for the owner

1. **Name.** Is "Sherpa" the name for the Everest port?
2. **Acceptance for a headless machine.** Answered (owner, 2026-11-27): a headless Challenge or Onyx without graphics is accepted on a serial console plus a network logon, in section 8.1.

## 10. Risks

| # | Item | Rating | Effect | What settles it |
|---|---|---|---|---|
| 1 | No byte-order source for IP19 or IP25 | unknown | No real-firmware route | S-1 |
| 2 | RAM and I/O overlap in the Monitor's map | inferred | Less RAM usable than the descriptors show | S-3 |
| 3 | No interrupt model | unknown | No devices after the clock | S-4 |
| 4 | DMA through IA, no register map | unknown | No disk | S-5 |
| 5 | SCSI part's command layer | unknown | New miniport instead of a reused one | S-7 |
| 6 | IO4 flash room and writability | unknown | Interim ARC stage only | S-9 |
| 7 | Seeded tables stand in for the CPU PROM | approximation | A model result is not a hardware result | S-1, S-10 |
| 8 | No emulator | observed | Every proof waits on model items 1 to 3 | section 7 |

## 11. Sources and exposure

chips `92a0517c` pages named at the top; the Guide pages 22 to 28; [authentic-firmware](authentic-firmware.md), [chain-load](chain-load.md), [windy](windy-nt-platform.md), [origint](origint-nt-platform.md), [graphics-kona](graphics-kona.md), [graphics-gr2](graphics-gr2.md), [the requirements note](../research/nt4-mips-requirements.md); QEMU `ef0dfe233d2` and iris `19e35da33` by `git grep`. No IRIX source, restricted software store, leaked Windows source or Windows Research Kernel was opened. Firmware-source facts reach this page only through chips and only as facts in our words, rated software expectation.
