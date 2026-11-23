# Independent review: the OrigiNT platform design

Reviewed: `docs/designs/origint-nt-platform.md` (626 lines) at Launcher `07fd04fb4ad`, on the Launcher branch that first held these documents. The reviewer did not write it. Scope was the seven focus areas in the review request.

## Method and sources

- Disassembled the shipped NT 4.0 MIPS `NTOSKRNL.EXE` and `NTKRNLMP.EXE` (kernel `NTOSKRNL.EXE` sha256 prefix `538c47cc`)
  with the MIPS `objdump` in the `re-toolchain` container (`-m mips:isa64 -EL`, flat load, base `0x10000`). Names come from
  the shipped `ntoskrnl.dbg` COFF symbols in the Library cache. Ghidra was not needed: every claim below rests on a short
  straight-line listing. Also read: `QL10WNT.SYS`, `SCSIPORT.SYS`, `VIDEOPRT.SYS`, `VGA.SYS`, `DC21X4.SYS`, `CIRRUS.SYS`,
  `S3.SYS`, `halfxs.dll`, `halr98b.dll`, and `TXTSETUP.SIF` from the Library cache `drivers/nt4-mips/` and a sibling
  scratch copy of the MIPS media. NT 4.0 DDK `NTDDK.H` for the MIPS IRQL constants.
- QEMU: `origin/sgi-origami` at `31bd5b20a13` (read with `git show`, nothing checked out or edited), the unlanded
  `bridge-le` worktree branch (`781a14432fc`, five commits) for the Bridge little-endian change, and the spike branch notes.
- Bridge spec rev 4.0 OCR text (Tables 31-35, 41-43, Appendix A, section 12 anomalies), Crossbow notes via the QEMU
  `xbow.rst`, and the Launcher datasheets `hub-processor-interface.md`, `hub-io-interface.md`, `bridge.md`,
  `origin2000-cpu-reset-mode.md`.
- No IRIX source, leaked Windows source or Windows Research Kernel was opened. Nothing was built or booted. Where a
  verdict needs a guest run it says so.

## Summary

| Severity | Count |
|---|---|
| blocker | 1 |
| should-fix | 13 |
| nit | 11 |

**Blocker.** R1: PCI I/O space is reached through a Hub big window to Bridge widget address `0x1_0000_0000`, which the
QEMU Bridge does not model (widget space is 2 GiB, header says the PCI I/O range is not modelled). `ql10wnt.sys` and
`dc21x4.sys` both need an I/O BAR, so milestones 4, 5 and the NIC half of 8 cannot pass as written. The fix is a
simplification: use the Bridge device windows in I/O mode.

**Verdict on the TLB refill fixup.** Technically sound and legal, but it is not the simplest route and is not needed for
milestones 1 to 6 and 9 to 10. The kernel installs the R10000 refill (`KiTbMiss` template for implementation 9, 14
instructions) by copying it to `0x80000000` before `HalInitSystem`, so a HAL can overwrite it; nothing else reads that
template. Bit 35 is a workable marker (FrameMask `0xf000` clears EntryLo bits 33:30, not bit 29). Against it: it patches
kernel exception code on every TLB miss, the run-time "generator" is more machinery than a verified fixed replacement, the
design misses that the UC bits need a 64-bit `dmtc0`, and the stock port-I/O drivers that matter first can avoid
`MmMapIoSpace` altogether (R2). Build it when the first memory-mapped consumer (a display linear frame buffer) arrives,
not before.

---

## 1. The TLB refill fixup

### R1 [blocker] PCI I/O through Hub big window 2 is not modelled; use device windows

Design 4.8 maps PCI I/O through Hub big window 2 to Crosstalk `0x1_0000_0000` and PCI memory through big window 1 to
`0x4000_0000`. In the model:

- `include/hw/pci-host/sgi-bridge.h`: `SGI_BRIDGE_WIDGET_SIZE` is 2 GiB and the comment above
  `SGI_BRIDGE_PIO_XLATE_BASE` says "Only this range is modelled; the 64-bit device alias above it and the PCI I/O range
  are not." `sgi-bridge.c` (line 2347) sizes the widget region from that constant; nothing sits at `0x1_0000_0000`.
- `sgi-hub.c` `sgi_hub_bwin_follow()` logs "unsupported I/O big window" for any entry with bit 12 set unless it is entry 0
  with slice 0. The design's windows set bit 12 clear (memory space), so the Hub side works, but the target is empty.
- The Bridge LE branch (`bridge-le`) covers register slots, device windows, `0x40000000` window, configuration and DMA
  placement. It adds no PCI I/O alias.

Both stock drivers need an I/O BAR: `ql10wnt.sys` imports only `ScsiPortRead/WritePortUshort` (no register accessors,
verified), so it most likely takes the ISP's I/O range (inferred; which range it picks depends on the resource list the
HAL gives it), and `dc21x4.sys` imports `NdisMRegisterIoPortRange` and no `NdisMMapIoSpace` (verified). So the first disk
and NIC milestones fail on the model, not on NT.

The design already has the answer and rejects it for a reason that does not hold. Section 4.8 says a VGA card needing
legacy I/O and memory at once cannot use one device window. But a Bridge device window is only an address selector
(Bridge spec Table 42: `DEV_IO_MEM` and `DEV_OFF` per register, 1 MiB granule, 2 MiB for devices 0 and 1); the window
number need not equal the card's device number (inferred: Table 42 ties a window to a device register, and nothing read ties
it to the card's IDSEL; the design should check this on the model first). One card can take two windows, one in I/O mode (`DEV_IO_MEM` = 0,
`DEV_OFF` = I/O address bits 31:20) and one in memory mode. The PROM already programs these windows (spike: device 0 =
`0x18001082`, memory mode, `DEV_OFF` `0x082`), the model already implements both modes (`device_window_io`,
`device_window_mem`, `sgi_bridge_aim_window`), and the windows live inside the 16 MiB small window at `widget << 24`, so no
Hub big-window table entry is needed at all. Legacy VGA fits: PCI I/O `0x3c0` is inside the window for `DEV_OFF` 0, and
memory `0xa0000` is inside a second window for `DEV_OFF` 0.

Fix: replace the big-window plan in 4.8 and the Hub table row in section 7 item 4 with a window allocator in the HAL
(8 windows, each a 1 MiB aligned PCI range and a space bit); `HalTranslateBusAddress` returns `0x0800_0000 +
window_offset + (address & 0xfffff)`. This deletes about 25 lines and the unreviewed model work in section 7 item 1's "Hub
big-window space" clause. The real Origin 200 Bridge is revision D (spike read ID `0x4c00206d`, field 4), so the
Rev C anomaly "mapping to PCI I/O at widget address `0x1_0000_0000` is wrong" (spec 12.5) does not apply to it, which is
why this is a model blocker and not a hardware one. The Octane's rev C Bridge has it.

### R2 [should-fix] A simpler route for port-I/O drivers: return AddressSpace 1 and a HAL-owned virtual address

Design 4.3(c) says the wrappers call `HalTranslateBusAddress` then `MmMapIoSpace` and "the HAL cannot intercept the
second call". For scsiport that is not so. `ScsiPortGetDeviceBase` (`SCSIPORT.SYS` `0x10610`) calls
`HalTranslateBusAddress` with the in/out `AddressSpace` variable at `sp+56`, and after a successful return does
`lw t1,56(sp); bnez t1,0x106f0`: if the HAL leaves a non-zero address space, it returns `Translated.LowPart` as the base
pointer and never calls `MmMapIoSpace`. `ScsiPortReadPortUshort` is `lhu v0,0(a0)` (`0x11150`), a plain dereference, so a
pointer works. The Jazz HAL does not use this branch (it
maps ports to physical `0x90000000 + port` and sets the address space to 0, `halfxs.dll` `0x80013e50`), but scsiport
accepts it.

The HAL therefore can give `ql10wnt.sys` a virtual address in a HAL-owned window with the I/O attribute and skip both the
marker bit and the refill. Needed: wired entries 3 and 4 (the kernel wires 5; `KiFlushRandomTb` at `0xaf294` flushes from
CP0 Wired upward, so entries 0-4 survive `KeFlushEntireTb`/`KeFlushCurrentTb`, which settles the design's unknown E7), and a
virtual address. The kernel leaves `0xffffc000` to `0xffffdfff` to the HAL (one even/odd pair, 8 KiB, the pair `HALFXS`
uses). That is two 4 KiB pages. Because BAR assignment is the HAL's job, `HalAssignSlotResources` can place all I/O BARs
(two 256-byte ISP BARs, a 128-byte NIC BAR) in one 4 KiB range of one I/O device window, so one page covers them.

Not verified: that `ndis.sys` (`NdisMRegisterIoPortRange`), `serial.sys` and `videoprt.sys` handle a non-zero returned
address space the same way. `NDIS.SY_` and `SERIAL.SY_` are compressed in the media copy and were not expanded;
`VideoPortGetDeviceBase` (`VIDEOPRT.SYS`) was found but its address-space branch was not traced to the end. Check each
before relying on this for it.

Fix: make the port-pointer route the first mechanism for stock port-I/O miniports and keep (c) as a later, display-only
mechanism (R4). Wired entries 3 and 4 stop being optional in 4.3(b), and the "where do the virtual addresses live"
unknown shrinks to "use `0xffffc000` pair, compact the BARs".

### R3 [should-fix] The fixup as designed is under-specified and partly wrong

Evidence from the kernel (symbols from `ntoskrnl.dbg`, addresses are link addresses):

- `KiTbMissStartAddress9.x` `0xb194c` to `0xb1984` is the R10000 template, 14 instructions: `mfc0 k0,Context; mfc0 k1,
  BadVAddr; sra k0,k0,1; mtc0 k0,TagLo; lwu k1,0(k0); lwu k0,4(k0); mtc0 k1,EntryLo0; mtc0 k0,EntryLo1; nop; tlbwr; nops;
  mtc0 zero,TagLo; eret`. Startup (`KiSystemStartup` `0x122a24` region) copies it to `0x80000000` through KSEG0 with
  plain `sw`, then calls `HalSweepDcache` and `HalSweepIcache` (`0x122ae8` onward, `jal 0xa4888/0xa4878`), only for
  processor 0. All of that precedes HAL phase 0, so the HAL can overwrite it, and the D cache is already clean when it does.
- Only `k0` and `k1` are free and both hold PTEs after the two loads. A bit-29 test needs a temporary. It can be done
  without a third register by testing PTE0 with `sll k0,k1,2; bltz k0,...` before reloading the address with `mfc0
  k0,TagLo` (TagLo holds the PTE address and is the kernel's own recovery state for a nested miss, see the
  `0xeb3c4` path), but the handler must keep TagLo set until the end and clear it on exit as now.
- The UC attribute is EntryLo bits 63:62. The template writes EntryLo with `mtc0`. The spike notes the model keeps UC
  through a `mtc0` of a 64-bit register while the manual is silent, and NT's choice of `lwu` for the R10000 suggests `mtc0`
  does carry the upper bits there. The I/O path must build bit 62 (`lui; dsll32; or`); use `dmtc0` so it does not depend on
  that, and say so in the design.
- Rough cost, my estimate from the listing and not measured: about 6 to 8 extra instructions on the common (RAM) path, 12
  to 14 on the I/O path, on a 14-instruction handler. QEMU has no timing, so "refill cost measured" in risk 1 can only be an
  instruction count on the model; a time needs hardware. It fits the 32-instruction slot (`0x80` bytes to the XTLB vector at `0x80000080`)
  only with care; I did not assemble it. The cost on hardware is a measurement the design already promises.
- Replace "generated at run time from the installed template" with: compare the 14 installed words against a known list
  and refuse to patch (log and keep stock behaviour) if they differ, then store a fixed, host-unit-tested replacement. A
  service pack or other build may differ; the design cites build 1381 only. This is shorter than a generator and decode
  test and safer.
- The patch point is single-CPU safe as stated: phase 0 touches only KSEG0/KSEG1 memory so it takes no refill while it
  writes. All CPUs share the vector, so one patch covers SMP.

### R4 [should-fix] Other kernel paths load EntryLo from a PTE and are not covered by a refill patch

`mtc0 ...,EntryLo0` appears outside the refill in `KeFillEntryTb` (`0xc119c`, uses `lw`), `KeFillFixedEntryTb`
(`0xae910`), `KeFillLargeEntryTb` (`0xb4024`), the process-swap path and the general-exception entry `0xeb358`. `KeFillEntryTb` has nine
call sites, in `MmAccessFault` (five), `MiSetDirtyBit`, `MiAddValidPageToWorkingSet`, `MiCheckPdeForPagedPool` and one
unnamed routine. An I/O PTE reaches them only if it is valid but not
dirty or not in the TLB. `MmMapIoSpace` (`0xf1b14`) builds each PTE from a template word in the kernel's globals with the cache field forced
to 2 (`and -57; ori 0x10`). Whether that template carries the dirty bit was not traced; the kernel's own fixed entries use
`pfn<<6 | 7 | cache<<3` (G, V, D). If the PTE is valid but not dirty, the first store takes a write-miss exception and
`KeFillEntryTb`. State which, and add a test that writes and reads a mapped I/O page after a forced TLB flush. Also note
that `KeFillEntryTb` and the nested-miss path at `0xeb390` use `lw`, which sign-extends PTE bit 31 into EntryLo bits 63:32,
a pre-existing hazard on the R10000 that the I/O PTEs avoid only because MmMapIoSpace leaves bit 31 clear.

### R5 [nit] Facts the fixup rests on, checked

- FrameMask: startup writes `0xf000` to CP0 register 21 (`mtc0 t2,$21` at `0x1226b8`, only when PRId implementation is 9).
  Bits 15:0 of FrameMask correspond to EntryLo bits 33:18, so `0xf000` clears 33:30 and leaves bit 29 (PA bit 35).
  Correct.
- `MmMapIoSpace` masks the page frame number to 24 bits and builds the PTE with the standard xor-shift macro; PA bit 35
  becomes PTE bit 29. It performs no check of the frame number against `MmHighestPhysicalPage`. Correct.
- The marker caps device PAs and RAM at nasid 7 (PA bit 35 is nasid 8's bit). The PFN database for 4 GiB spacing is
  about 24 MiB per node, so stage 4 is limited by memory long before nasid 8. Fine.
- The design says (4.3(a)) a TLB miss with KX set "takes the XTLB vector that NT does not install". That is wrong: the
  kernel installs `KiXTbMiss` (R10000 variant `KiXTbMissStartAddress9.x`, `0xbc974` to `0xbc9cc`, 22 instructions) at
  `0x80000080`. It handles sign-extended compatibility addresses like a normal refill and jumps to `KiInvalidUserAddress` for
  others. So a stray miss in the KX window is serviced, not fatal. The conclusion (keep the window leaf-only) holds; the
  stated reason does not. Fix the sentence and drop the "inferred" on it.

---

## 2. The KX window device-access pattern

### K1 [nit] The reading of NEC's HAL is right

`halr98b.dll` `HalpReadPhysicalAddr` (`0x8002113c`) and `HalpReadAndWritePhysicalAddr` (`0x80021178`), disassembled:
`lui t6,0x2000; ori t6,t6,0x80` (Status `0x20000080`: CU1 and KX, IE and the interrupt mask clear), `mfc0 t7,Status;
mtc0 t6,Status`, padding nops, `lui t1,0x9000; dsll32 t0,t1,0; or t0,t0,a0; lw v0,0(t0)`, `mtc0 t7,Status`. NEC uses
attribute 0 (`0x9000...`) and a 32-bit `lw`; the design's `0x9200...` (attribute 1, I/O) and `ld`/`sd` match the model
(`r10k_addr.c` takes the attribute from address bits 58:57 for cache algorithm 2) and Linux's `IO_BASE`. Fine.

### K2 [should-fix] State the Status write exactly, and the interrupt and exception rules

The design says "interrupts off, `Status |= KX` (CU1 kept)". NEC does not OR: it writes a fixed `0x20000080` so IE, IM,
EXL and ERL are all clear for the window. An OR into a Status with IE set leaves the window interruptible, and what an
interrupt does with KX set was not checked. Specify the NEC form: save Status, write `CU1|KX`, hazard padding as NEC has it
(the listing shows nops after each `mtc0 Status`), one access, restore, and no mapped access in between. NMI and cache error
remain possible, and a data bus error inside the window (an empty widget on hardware) reaches the HAL's `DataBusError`
routine with KX still set, which the design already treats as a HAL bug. Safe against TLB misses for the reason in R5,
not for the reason given.

### K3 [nit] Cost

Two `mtc0 Status` with hazards plus an uncached access per register. `KeQueryPerformanceCounter` (`PI_RT_COUNT`), the
device ISR (PEND0, Bridge `INT_STATUS`, IOC3 status) and `HalDisplayString` all go through it. Acceptable; measure on the
model with a counter and report, since the design promises measurements elsewhere.

---

## 3. Interrupt map and Hub levels

### I1 [nit] The Cause-line map and registers agree with the sources

Datasheet `hub-processor-interface.md` (hardware interrupt 0 to 4 = bank 0, bank 1, RT comparator, profile comparator, Hub
errors; Count/Compare on the processor's own line) matches the design table, and the model wiring in `sn0.c`
(`SN0_HUB_CPU_IRQ_BANK0..PROF` onto `env->irq[2+n]`, so IP2 to IP5; IP6 Hub errors "not modelled"). Registers: `PI_INT_MODIFY`
`0x90` (number bits 6:0, bit 8 = set), pending `0x98`/`0xa0`, masks `0xa8`, `0xb0`, `0xb8`, `0xc0`, RT compare `0x108`/`0x110`,
all as in `sgi-hub.c`. Pin to device mapping matches `sgi_bridge_map_irq` (`pin & 1 ? slot ^ 4 : slot`), the IOC3 SuperIO
pin 3 on IP29 and 4 on BaseIO (`baseio.c`), and `INT_ADDR`/`INT_FLD` per spec Table 35. `INT_MODE` bit i makes the model
send a clear packet (`sgi_bridge_update_pin`). Levels 16 to 23 are clear of the Hub's fixed first-bank bits 0 to 6 (cross-call
bits 5 and 6 included). Levels 64 and 65 are in the second bank, where the datasheet says the firmware reserves a block
without saying which; the model's PROM is known to use bit 113 only. Check 64 and 65 against the stock PROM's use
before fixing them (`PI_INT_MODIFY` writes and `PEND1` reads on the model show it).

### I2 [should-fix] IRQL table: state it once, and use the DDK for the constants it answers

The stage text says "windo2's table `3,4,5,5,6,7` with IP3 unused" and then lists IP3 to IP6 at `I`, the clock at "clock
level" and the RT comparator "bring-up fallback" at `I`, with the final values deferred to milestone 3. The MIPS `NTDDK.H`
in the project's DDK media (line 4503) defines `IPI_LEVEL 7`, `POWER_LEVEL 7`, `SYNCH_LEVEL = IPI_LEVEL - 1` (6),
`PROFILE_LEVEL 8` and `HIGH_LEVEL 8`. So `I` is 7 now; only the clock level is a choice (windo2 uses 7 on IP7, the NEC HAL
keeps IP7 at 8). Give one table of Cause line, IRQL and `IrqlMask`/`IrqlTable` bytes per stage, and shrink risk 6 to the
clock level and the `HalpIpi` entry convention. The design lists "DDK constants for the MIPS IRQL levels" as not verified;
they are in the DDK on the media.

### I3 [should-fix] State what the shim leaves quiet

Entry state lists "interrupts quiet" as a firmware duty, but the contract (6.1) does not say which registers. After the
PROM the Hub has masks and pending bits set (the PROM uses second-bank pending bits as mailboxes), RT comparators may be
armed, the Bridge `INT_ENABLE` and IOC3 `SIO_IES` have PROM values, and the ISP1040 may have its RISC state up. List them
in the shim contract or have HAL phase 0 clear all four before Status.IE is ever set, and reset the ISP1040 and IOC3
state the shim's polled drivers touched (see F2).

### I4 [nit] Device list under stage 2

4.8's "devices 5 to 7 option slots" is the Origin 200 only. On the Origin 2000 BaseIO the IOC3s are at devices 2 and 6 and
the RAD1 audio ASIC at 7 (`baseio.rst`); there are no PCI option slots. Milestone 9 "repeat unchanged" therefore cannot
include the NIC test; say so.

---

## 4. Driver verdicts

### D1 [should-fix] `ql10wnt.sys`: the map entry does load it; update the unverified items

Verified in the shipped `TXTSETUP.SIF`: `[Map.SCSI]` line 3133 `ql10wnt = *QL10WNT`, `[SCSI.Load]` line 3164
`ql10wnt = ql10wnt.sys,4`, display name line 4311 ("QLogic PCI SCSI Host Adapter"), file line 1577. So an ARC
`ScsiAdapter` node whose identifier contains `QL10WNT` selects it with no CD patch, as the design says. Resolve the two
"unverified" statements:

- PCI ID: it is not in instruction immediates. The ASCII strings `1077` and `1020` sit contiguously in `.data` at
  `0x12e74` (`VendorId`/`DeviceId` strings for `ScsiPortInitialize`). `1077:1020` matches the model (`0x1077`) and the
  Origin 200 (spike: ISP1040 `0x10201077`).
- 16-bit port accesses: right. Fourteen imports, no `ScsiPortReadRegister*`, only `ScsiPortReadPortUshort` and
  `ScsiPortWritePortUshort`, both plain `lhu`/`sh` through the pointer from `ScsiPortGetDeviceBase` (R2). The driver also
  downloads RISC firmware from its `.data` through mailbox commands; the model accepts a download and never executes it
  (`qlogic-isp.c` header), which suffices, but the model's mailbox command set is sourced from other drivers. No milestone
  before 4 exercises the NT driver's sequence. Add a model-side probe (shim-le can run it) or accept that milestone 4
  carries the risk, and say it.

Also list the HAL-side duty for DMA addresses in 4.7: `HalAllocateCommonBuffer`'s `LogicalAddress`, not only
`IoMapTransfer`, must return `P + 0x8000_0000` (`ScsiPortGetUncachedExtension` is expected to use it; not traced).

### D2 [should-fix] `dc21x4.sys`: workable but not the best first NIC

`dc21x4.sys` imports `NdisMRegisterIoPortRange` and `NdisMPciAssignResources` and no `NdisMMapIoSpace` (verified), so it
needs the I/O BAR route (R1/R2) and a check of how `ndis.sys` treats the returned address space (not verified). Its strings
name DC21040, DC21041, DC21140 and DC21142; QEMU's `tulip` presents a DC21143, device id `0x0019`, the 21142 family
(inferred, matches the design). The same media also carries `AMDPCN.SYS` (`TXTSETUP.SIF` line 174) and QEMU's `pcnet`
(AMD 79C970A, `PCI_DEVICE_ID_AMD_LANCE`) is the older, well-exercised NT-era NIC model. Neither was run. Recommend pcnet as
the first NIC and tulip second, or test both in the same milestone, rather than choosing on strings alone. Do not put
this milestone on the Origin 2000 BaseIO (I4).

### D3 [nit] Display analysis is correct; one more stock candidate

`s3.sys` imports `VideoPortInt10` and `VideoPortScanRom` (verified), so it needs an x86 BIOS call. `cirrus.sys` imports no
`Int10`, uses port, banked-memory and `VideoPortSetTrappedEmulatorPorts` calls, and maps its frame buffer with
`VideoPortMapMemory`/`VideoPortMapBankedMemory` (verified). The design says `vga.sys` was not inspected. It is on the media
(`VGA.SYS` in the sibling copy): it imports no `Int10`, only port, register and `VideoPortMapMemory` calls and
`VideoPortSetTrappedEmulatorPorts`. A stock generic VGA path to QEMU's `VGA` device (whose legacy ports sit in PCI I/O
`0x3c0` and memory `0xa0000`, both reachable by two device windows, R1) is therefore a candidate that should be tried
before writing a new `bochs-display` miniport; setup's loader names `vga.sys` already (requirements note 4.7). A user-mode
mapping of the frame buffer probably does call for the refill fixup (not traced), which is where (c) earns its place.
Not run.

### D4 [nit] `serial.sys` on the IOC3

Unverified as the design says. Specify the ARC `SerialController` node resource type (port vs memory) when the milestone is
written; by R2 an I/O-style resource is the cheaper one if `serial.sys` honours a returned address space.

---

## 5. Firmware: shim plus harness-triggered restart

### F1 [should-fix] The shim-be image cannot sit "beside" an NT MBR disk

The PROM loads the BE stage from an SGI volume header or the network. A volume header and a PC MBR both own sector 0: the
header's partition table (offset 312, 16 x 12 bytes) overlaps the MBR table at offsets 446-510, so one disk cannot be both.
"A small SGI-labelled partition beside the NT disk" must mean a second, SGI-labelled disk (or netboot), and the harness
loops in section 8 must say which. In emulation the cheapest is PROM netboot of the ELF from a host TFTP directory through
QEMU's user networking (the design already says Linux and OpenBSD load that way), which needs no disk image build at all.
The design does not say how the harness learns that shim-be has stopped before it sets `x-restart-little-endian`; use a
console marker line plus a QMP wait, and name it in milestone 2.

### F2 [should-fix] Quiesce the devices the shim used, and test restart

shim-le drives the ISP1040 by polling. NT's driver then expects a chip in reset and downloads its own firmware. The shim
must reset the ISP1040 and leave the IOC3 as the PROM left the pending bits. Also, no milestone tests `HalReturnToFirmware`
(restart/halt), the boot-variable write, or the RTC, yet 4.10 and risk 13 give them real design weight and the restart loop
(hub reset, PROM runs again, shim-be autoloads, harness repeats the restart) is the least conventional part. windo2's
milestone 8 includes "Restart returns through the firmware"; add the equivalent to milestone 3 or 4.

### F3 [nit] The design's "no hardware counterpart" is now partly answered

Datasheet `origin2000-cpu-reset-mode.md` (independently reviewed) shows the R10000 reset mode word `0x1211a785` lives in node
flash at offset `0x64`, the PROM compares CP0 Config against it on cold start (LED `0xb4` on mismatch), and the R10000 loads
that mode from the system data bus at power-on reset with a soft reset preserving it. So the hardware route that bit 15 would
have to follow is a flash word with bit 15 clear plus code in the same flash that runs little-endian; the question left
is who drives the bus at reset from that word (inferred to be the Hub). Cite it in 6.2's closing paragraph and in
ip27-feasibility blockers B1 and B2. It does not change the emulation plan, which the owner accepted.

### F4 [nit] Stage inputs that the Bridge LE change now fixes

`bridge-le` documents: Bridge registers sit at the slot offset `+0` for a little-endian system (B5, model approximation, not
`+4`); configuration places bytes as a swap-clear window (B2, natural lanes, approximation); DMA uses the swap bits with sense
reversed (B3, inferred); ATE, flash, SSRAM and packet windows keep the big-endian arrangement. Update B2 and B5 from
"unknown" to "model approximation" and make `BridgeRegLane` 0 by default. B7 is wrong as written: at `31bd5b20a13` `qlogic-isp.c` and `sgi-ioc3.c` declare `DEVICE_LITTLE_ENDIAN` (the Hub and
Crossbow regions are `DEVICE_BIG_ENDIAN`); the lane handling is in the Bridge window ops, not the device declarations.
Correct the sentence.

---

## 6. Over-engineering and length (626 lines)

### L1 [should-fix] Cut about 150 to 200 lines

The owner wants the simplest design that is not janky. Cuts, with line numbers in the reviewed file:

| Cut | Lines | Why |
|---|---|---|
| Stage 4 (4.12, the stage-4 paragraph in section 3, milestone 11, risk 14, section 7 item 10) | 100-103, 388-395, 581, 605, 561 (about 25) | Speculative, no acceptance test can be concrete. State it as a one-line out-of-scope item. |
| Long-term rebuilt PROM (6.3) | 525-534 (10) | A pointer to the PROM pipeline design is enough. |
| Wired entries 3 and 4 as "optional hot path" (4.3(b)) | 158-174 (17) | Becomes the port-pointer mechanism (R2); rewrite in 6 lines. |
| Refill extension (4.3(c)) | 176-194 (19) | Defer to the display milestone; reduce to 8 lines with the fixed-replacement rule (R3). |
| Big-window programming and table (4.8 first half, 7 item 4) | 303-322 (about 20) | Replaced by the device-window allocator (R1), which is shorter. |
| Display table (5.5) | 451-461 (11) | Out of scope until milestone 7; keep the s3 and cirrus verdicts in two lines and add `vga.sys`. |
| Section 4.6 cache routines | 261-280 (20) | Restates the NEC reading; reference it and list only the three differences (both ways always, no secondary-I, `HalZeroPage`). |
| Risk table (9) | 588-607 (20) | About half repeat inline ratings. Keep the rows with an action. |
| Section 10 sources | 609-626 (18) | Six lines. |
| Section 2 table | 56-68 (13) | The Bridge LE branch now holds B1 to B5 in its manual page; link to it and list only what OrigiNT needs of it. |
| 4.11 SMP and 4.9 Crossbow | 336-353, 366-386 (about 40) | Stage 2 and 3 notes: keep 10 lines each, or move to a "later stages" note. |

That is roughly 150 to 200 lines, bringing the stage 1 design to about 430 to 480 lines. The remaining structure
(HAL inventory, interrupts, clock, DMA, firmware contract) should stay.

Two simplifications that are not cuts: (1) the generated refill and its decode test become a fixed word list with a match
check (R3); (2) the display plan tries stock `vga.sys` before a new miniport (D3). Also fold 4.2 step 3's HAL zeroing of the
secondary-I PCR fields into the firmware contract: report only a `SecondaryDcache` node (type 6) in the ARC tree so the
loader never fills the secondary-I fields (the NEC reading, section 7). The design lists "one secondary entry" without
saying its type.

---

## 7. Milestones: concrete and passable on QEMU?

### M1 [should-fix] Milestones 4, 5, 7 and 11 are not passable or concrete as written

| # | Verdict | Notes |
|---|---|---|
| 1 Image shape | passable, concrete | host only. |
| 2 Handover | passable if two things exist | needs the unlanded `x-restart-little-endian` (spike branch only) and a way for the PROM to load shim-be (F1). Say how the harness detects "shim-be done". |
| 3 Clock and interrupts | passable, concrete | "boot reaches `0x7B`" needs the whole loader and ARC layer, so it is really the integration test of milestone 2 plus the kernel; fine. Name the property that sets "the model's configured rate". Add the restart test (F2). |
| 4 Disk | blocked as written | R1 (I/O BAR route not modelled) and D1 (ISP command sequence untested). With R1 fixed, concrete. |
| 5 Model assumptions | concrete, wrongly ordered | The assumptions are what 3, 4 depend on; run them first, from shim-le, without NT. The Bridge LE branch already carries a 679-line qtest for slots, windows, configuration and DMA placement; this milestone should only cover what needs a guest (the bus-master write seen from the CPU needs a named initiator, for example the ISP mailbox "dump RAM" path). |
| 6 Console and keys | passable, two deliverables | split serial from keyboard; the serial row needs the ARC resource type (D4). IOC3 keyboard has a model (`sgi-ioc3-kbc.c`, `SIO_IR` bit 22). |
| 7 Text setup | not concrete yet | five acceptance steps in one row and a PCI display in the Origin 200 option slot that section 7 item 5 says "not tried". Split as windo2 does (display, keyboard, disk). Needs R1 for legacy VGA ports. |
| 8 Desktop | concrete in parts | rectangles at 8/16/32 bpp are concrete; the NIC ARP check is concrete and passable (user-mode network replies to ARP) but belongs in its own milestone, and depends on D2. |
| 9 Origin 2000 node 0 | passable | `origin2000` and the Crossbow exist; I4 means the NIC part cannot repeat. The forced bus error check relies on `PI_ERR_STATUS` (modelled). |
| 10 Second CPU | passable but slow | two round-robin little-endian CPUs (no MTTCG); say the shim parks slice B and what the harness restarts. Needs `NTKRNLMP.EXE` as the kernel. |
| 11 Second node | not concrete | cut (section 6). |

Missing: restart/halt, boot-variable write-and-reboot, RTC date test.

---

## 8. Additional findings

### X1 [nit] Phase 0 secondary-cache wording

4.2 step 3 zeros `0x49c`/`0x4a0` after the kernel has already derived `IcacheFillSize` from them (startup `0x1227b4..0x1227f4`).
Harmless but it is cleaner to avoid the secondary-I fields in the ARC tree (section 6).

### X2 [should-fix] `HalAssignSlotResources` and the Interrupt Line register

windo2 3.8 says interrupt lines come from the HAL table, not the Interrupt Line register. For OrigiNT the pin depends on
device number and INT pin through the swizzle `slot` or `slot ^ 4`. Specify that `HalAssignSlotResources` writes the
chosen Bridge pin number into the card's Interrupt Line byte, so every reader (`HalGetBusData`, NDIS, scsiport) sees the
same value and `HalGetInterruptVector` needs no slot context. Today that mapping is left implicit.

### X3 [nit] What was found correct and need not change

- Kernel startup, TLB count, `KeNumberProcessIds`, Wired = 5 and entries 3, 4 left for the HAL, R10000-only `lwu` refill:
  all as the design says (`0x1226a0`, `0x1226cc..0x1226d8`, `KiTbMissStartAddress9.x`).
- `KeFlushEntireTb` and `KeFlushCurrentTb` flush from Wired upward (`KiFlushRandomTb` `0xaf294`); `KiFlushFixedTb`
  (`0xa08ec`, indices below Wired) is called from startup at `0x1226e0`, the only caller seen (the INIT section was read for
  startup only).
- B4 (clearing `SYS_END` by a big-endian read-modify-write and surviving the CPU-only restart) is observed in the spike and
  consistent with the Bridge LE branch ("the model does not look at the processor's own mode").
- Hub register offsets and the Hub small-window map (`PI` `0x01000000`, `MD +0x200000`, `II +0x400000`, `NI +0x600000`,
  node alias `0x01800000`) agree with `sn0.c` and `hub-io-interface.md`. The big-window numbering trap (hardware windows
  1 to 7, table entries 0 to 6 at `0x400160`, entry 6 reserved for widget 0 by firmware) means the design's "window w" must
  say entry `w - 1`; moot if R1 is taken.

## Not checked

- No guest was booted. The refill replacement was sketched, not assembled or run. The stage-3 instruction count is an
  estimate.
- `ndis.sys`, `serial.sys` and the tail of `videoprt.sys`'s `VideoPortGetDeviceBase` address-space branch.
- The ISP1040 model against the NT driver's mailbox sequence.
- Crossbow 4.9 details beyond the machine page; the Crossbow ASIC specification text itself was searched but not read.
- Hardware behaviour of anything marked inferred or unknown in the design.
