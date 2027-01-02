# Replan: from spikes to a product

> Earlier plan. [program.md](program.md) supersedes this page for goals, workstreams, status and next steps. This page stays as the record of the
> spike-era analysis, the NT facts it collected and the owner's rulings (section 10.1), which have decision records in [../decisions/](../decisions/README.md).
> Status lines were written 2026-11-23 to 2026-11-26 and are not kept current; where one is replaced, it says so and names the current record.

The spikes proved that Windows NT 4.0 for MIPS can run on SGI hardware
models. The Indy (in iris) and the Origin 200 and Origin 2000 (in QEMU)
reach the NT desktop. On the O2, stock `aic78xx.sys` reads the SCSI
disk and the NT ARC stage boots it to the desktop on the O2 QEMU
branches, where our MACE Ethernet miniport answers ping both ways. A Rust rebuild of the O2 PROM matches the
stock menus. This plan keeps what worked, replaces what was scaffolding,
and orders the work that remains.

Grades follow the project's usual scale: observed (seen in a run or a
shipped binary), established (a cited specification), software
expectation (what shipped software assumes), inferred, approximation and
unknown.

## 1. What the spikes taught us

- **NT runs on these machines with a native HAL.** Three HALs
  (Indy, IP27, O2) implement the 69 exports NT needs. NT's multiprocessor
  kernel runs on two CPUs of one Origin node. Observed.
- **Stock Microsoft drivers carry more than expected.**
  - `ql10wnt.sys` boots NT from the Origin 200's ISP1040 disk (about
    5,150 DMA transfers, observed).
  - `aic78xx.sys` scans both O2 SCSI buses, reads the disk, mounts
    SystemRoot and loads `ntdll.dll`, and the O2 reaches the desktop
    through the ARC stage (observed on the O2 QEMU branches, windo2
    notebook 2026-11-24). A checksum error on the way was a
    scatter-gather bug in QEMU's AIC-7880 model, not the driver, and is fixed.
  - Stock `i8042prt` drives the Indy's real 8042 (observed).
- **Only IP27 needed to touch NT's kernel.** The Indy and O2 HALs patch
  nothing. The IP27 HAL rewrote NT's TLB refill handler and stubbed
  `KeFillLargeEntryTb`, because NT's 32-bit page-table entries cannot
  express the uncached "I/O" attribute that IP27 widget space requires.
  Observed. The IP27 HAL work has removed both (section 3.6).
- **The scaffolding is now the problem.**
  - devarc is a development ARC loader. It provides ARC behaviour no SGI
    firmware has, and it booted from RAM disks, not from Setup.
  - Drivers are named by port (`originfb`, `originkbd`, `o2kbd`,
    `gbe.sys`, `newport.sys`, `wdhpc3`, `seeqhpc3`), not by chip.
    `originkbd` and `o2kbd` are the same source built twice.
  - Chip logic lives in port crates (section 2.4). The Bridge code exists
    only inside the IP27 HAL. The register-access layer is written twice.
    Four drivers share code through `#[path = ...]` includes, because
    drivers build with `--emit obj` and link no dependency crates.
  - `originfb` drives QEMU's Bochs VGA card, which no SGI machine had.
  - At the time no machine had run NT Setup (it now runs on five:
    [program.md](program.md), W5). Every installed disk came from QEMU's
    Jazz (`magnum`) machine and was then patched by `tools/ntdisk` and
    `ip27/guest/hivepatch.py` (section 7.1).

So the answer to "is it a clean HAL and driver story?" is no. The pieces
are sound; they are organised by port instead of by chip.

## 2. Target architecture

### 2.1 Principles

1. Code is organised by chip. A machine is a list of chips plus glue.
2. Every NT binary is named for the chip or family it drives, never for
   a port or a machine.
3. Stock Microsoft drivers stay wherever they work, and Microsoft's
   files stay unedited.
4. Each machine runs the device its real configuration shipped with.
   Emulator-only devices are test fixtures, labelled as such.
5. No HAL patches NT code. Where a mechanism must remain, it is opt-in,
   named, and justified below.

### 2.2 Crate layout

Names follow ruling 1 (section 10.1).

- **Core**
  - `hal-common`: export table, IRQL and dispatch tables, the
    `HalDispatchTable` forwarders (today copied three times), clock
    arithmetic, stall, performance counter, DMA adapter model, banner,
    and the environment-store interface (section 4.2).
  - `mips-cpu`: two families. R4000 class (R4400, R4600, R5000: Indy,
    Indigo2, O2) and the R10000 family (Origin, Octane, IP35). Cache
    sweeps, page operations, and a `wired` module that owns every HAL
    wired TLB entry and the KX window (budget in section 3.2).
  - `mmio`: one register-access, record and replay layer, replacing the
    two copies in `ip27hw` and `o2hw`.
- **Chip crates**, each pure logic over a backend trait with a
  recording backend, as `ip22hw` does today:
  - host and interrupt: `mc`, `int2`, `crime`, `heart`, `hub`,
    `bedrock`;
  - bus: `hpc3`, `mace`, `xbow`, `bridge` (Bridge, XBridge and PIC, one
    crate with revision parameters, taking today's
    `ip27/hal/src/pci.rs`);
  - I/O: `ioc3`, `ioc4`, `ps2` (scan-code set 2 to 1);
  - storage and network: `wd33c93`, `isp`, `seeq8003`, `ioc3-eth`,
    `mace-eth`;
  - clocks and NVRAM: `ds1386`, `m48t35`, `ds1687`, and the O2 flash
    environment segment;
  - display: `newport`, `gbe`, `rad4`, later `mgras`, `kona`.
  `ip22hw` is split into these; `ip27hw` becomes `hub`, `bridge`,
  `xbow` and `ioc3`; `o2hw` becomes `crime` and `mace`.
- **Machine HALs** (`hal-ip22`, `hal-ip27`, `hal-ip30`, `hal-ip32`,
  `hal-ip35`) only name their chips, map each Cause line to an IRQL and a
  demultiplexer, choose the clock source, read the firmware's platform
  description, and implement restart. No machine HAL issues raw MMIO;
  a lint enforces it (the chip crate split).
- **Driver glue crates**, one per `.sys`, depend on chip crates. This
  needs the archive-member link step the HAL build already uses, instead
  of `--emit obj`. That fix is inferred and is the first thing workstream
  A proves.

In NT 4.0 the HAL owns PCI configuration and translation
(`HalGetBusData`, `HalTranslateBusAddress`, `HalAssignSlotResources`);
there is no PnP bus driver. So `bridge`, `mace` and `xbow` are HAL
libraries and produce no `.sys` of their own (established NT 4.0
architecture).

### 2.3 Driver families by chip

| Family | Chip | Machines | Binary | State |
|---|---|---|---|---|
| SCSI | ISP1040 | Origin 200/2000, Octane | stock `ql10wnt.sys` | observed booting |
| SCSI | ISP1040 + ISP12160 | Origin 2000, IP35 | new `ql12160.sys` miniport (ruling 2) | stock claims only `1077:1020` (observed); patching the ID was rejected; boots the Fuel from its onboard ISP12160 on QEMU ([program.md](program.md), W7) |
| SCSI | AIC-7880 | O2 | stock `aic78xx.sys` | reads the disk and reaches the desktop on the O2 QEMU branches, through the ARC stage (observed, windo2 notebook 2026-11-24) |
| SCSI | WD33C93A behind HPC3 | Indy, Indigo2 | ours, renamed from `wdhpc3` | observed reading disk |
| Network | Seeq 8003 behind HPC3 | Indy | ours, renamed from `seeqhpc3` | never run under NT |
| Network | IOC3 Ethernet | Origin, Octane, IP35 | `ioc3net.sys`, ours | observed: ping 10 of 10 both ways on the Origin 200 (QEMU `fcb8415d77e`); needs the HAL to set the IOC3's DMA swap bits; station address from the registry |
| Network | MACE Ethernet | O2 | `macenet.sys`, ours | observed: ping 10 of 10 both ways on the O2 QEMU branches (`o2-net`); from the MACE specification's Ethernet chapter, OpenBSD `mec(4)` and Linux `meth`; station address from the registry; the byte order of descriptors for a little-endian CPU is an approximation |
| Network | BCM5701 | Origin 350 | new, late | NT 4.0 MIPS ships none (inferred) |
| Keyboard/mouse | 8042 | Indy | stock `i8042prt` | observed |
| Keyboard/mouse | IOC3, IOC4, MACE PS/2 | Origin 200, Octane, IP35, O2 | one `ps2` family replacing `i8042prt`, chip backends | IOC3 observed; O2 driver built on the O2 branch |
| Keyboard/mouse | RAD4-KM DUART | Origin 2000 | `ps2` backend | new; needed only if ruling 8's RAD4-KM alternative is taken |
| Keyboard/mouse | Z85C30 | Indigo | backend | new |
| Serial | 16550-compatible on IOC3 | Origin 200 (Origin 2000 not run) | `ioc3ser.sys`, ours (stock `serial.sys` cannot address the IOC3's byte lanes: inferred) | observed: a 4 KiB file both ways over COM1 at 9600 and 115200 baud on QEMU, polled |
| Serial | 16550-compatible on IOC4, MACE | IP35, O2 | stock `serial.sys` if it copes | unknown: register spacing and width untested |
| Serial | Z85C30 | Indy | new | none exists; stock `serial.sys` crashes on it (observed) |
| Video | Newport | Indy | ours, shadow + DPC push | observed 1280x1024x8 |
| Video | GBE | O2 | ours, shadow + tile copy | observed: O2 desktop through the ARC stage, 8-bit mode only (windo2 notebook 2026-11-24) |
| Video | RAD4, RAD4-KM | Origin 200 (RAD4), Origin 2000 (RAD4-KM in the XIO PCI carrier) | `rad4.sys`, ours | observed: Origin 200 desktop at 1280x1024x32 through a Hub big window; Origin 2000 desktop, one node and two, on a RAD4-KM behind the carrier's own Bridge (PCI bus 1, 2026-11-25) |
| Video | RAD1 | Octane | later | not studied |
| Video | IMPACT (MGRAS) | Octane, Origin 2000, Origin 200 GIGAchannel | later | QEMU model exists |
| Video | VPro (Odyssey) | Octane2, Fuel, Tezro | later | QEMU model exists |
| Video | InfiniteReality (KONA) | Onyx2 / Origin 2000 | last | QEMU model exists |

The RAD4 uses stock `framebuf.dll`; every other head gets its own display DLL (ruling 20, amended).

`originfb` (Bochs VGA) becomes a QEMU test fixture, not a product
driver. `pcnet` or `tulip` with stock `amdpcn.sys` / `dc21x4.sys` may
serve the same role for networking until IOC3 and MACE Ethernet exist
(inferred to work; not run).

### 2.4 Where each chip's code lives today

Superseded: the chip crates, chip-named drivers, `ps2port` and `tools/lint-mmio` are built ([program.md](program.md), W11, "Largely done"), so the table of where each chip's code sat before the restructure no longer applies. Old text: `git show 5e1f9a9323e1:docs/plans/replan.md`.

### 2.5 RAD4, the authentic Origin 200 display

From the QEMU `psitech-rad4` manual page:

- PCI `12d1:0104` (RAD4) and `12d1:0105` (RAD4-KM). PLX 9060 bus
  interface with no byte swapping (established).
- BAR0 128 bytes of PLX registers; BAR2 16 MiB holding the 8 MiB
  framebuffer and board registers; BAR3 1 MiB for the KM controller.
  BAR sizes on a real card are unknown; the model's are an
  approximation.
- 13 modes, all 32 bits per pixel, stride 4 × width; RGB in bits 23-0,
  overlay byte in 31-24; stores merge under a plane mask; RGB561 RAMDAC
  (software expectation).
- With the Bridge swap bits clear, as IRIX leaves them, a little-endian
  CPU's dword lands as stored, so `framebuf.dll` can draw straight into
  BAR2 with no shadow (inferred).

The miniport programs the PLL and timings from the mode table, sets the
plane mask to `0x00ffffff`, loads the RAMDAC for direct colour and
reports a 32-bpp linear mode. Interrupts are optional at first.

**Why RAD4 needs a second route.** The OrigiNT design (section 4.8)
sends all PCI through Bridge device windows, which are 1 MiB (2 MiB for
devices 0 and 1). That holds for every other device, and is why
`originfb` was cut to 800x600x16. RAD4's BAR2 is 16 MiB and cannot fit
one, so the HAL aims a Hub big window at the Bridge's large PCI memory
range. Device windows remapped a slice at a time defeat a linear
framebuffer for `framebuf.dll`, so they are only the fallback. The big-window
route is built and runs the Origin 200 desktop (section 3.6).
QEMU needs no Hub change for this. Its memory-space big
windows work for all seven entries and any 512 MiB slice; only
I/O-space entries are limited (to entry 0, slice 0). The Bridge's
translated window at widget offset `0x40000000` is PCI memory from
address 0, so a window entry naming the Bridge's widget with slice 2 or
3 (widget offsets `0x40000000` to `0x7fffffff`) reaches any BAR below
1 GiB, including a 16 MiB BAR2 (observed: a store from a running
processor through such an entry landed in a RAD4 framebuffer's last
word on the Origin 200, and re-aiming the slice moved it off the card;
see the origint notebook, 2026-11-23). A comment in QEMU's Bridge header says
IRIX 6.5.30 maps RAD4 this way (not re-checked here).

The Origin 2000's RAD4-KM sits in the XIO PCI carrier (QEMU's catalogue slots `io2-pci-0` to `io2-pci-2`), behind a second Bridge at Crossbow
widget 12, which NT sees as PCI bus 1: the stage describes the carrier as a second `PCI` node, aims Hub big window 1 at that Bridge, and the HAL's
`HalGetBusData`, `HalTranslateBusAddress` and `HalAssignSlotResources` answer for bus 1 (2026-11-25).

The Origin 200's HAL also paints its blue boot text on the RAD4: the stage brings the card up and describes it in
the display node, and the HAL draws through the shared console ([hal-boot-display.md](../designs/hal-boot-display.md)).
The O2's HAL does the same on the GBE, and the console honours the kernel's cursor calls and takes one lock (2026-11-25).

### 2.6 IMPACT, VPro and InfiniteReality, later

Designed in [big-iron-graphics.md](../designs/big-iron-graphics.md). None of the three boards has a CPU-addressable frame
buffer, so each driver is a shadow buffer with a refresher under `framebuf.dll`, and each boot display is rectangles and
glyph rows into the pixel mode the firmware left, through the `Head` trait of [hal-boot-display.md](../designs/hal-boot-display.md).
Order: IMPACT first (no microcode), InfiniteReality text on the Onyx2, VPro once an IP30 or IP35 HAL runs; the
InfiniteReality desktop, which loads SGI microcode (ruling 21), comes last. The reverse-engineering requests are answered
(2026-11-25). Every head must also draw a STOP screen after logon, by a polled path the HAL's backend switches to once a video
driver has run; there is no ARM restart, since our emulators do not model the KONA ARM.

## 3. Removing the kernel patches

### 3.1 The mechanism

NT's `HalTranslateBusAddress` contract lets the HAL return
AddressSpace = 1, meaning "this value is already a usable kernel
pointer; map nothing". Disassembly of the shipped build 1381 MIPS
binaries on the NT 4.0 Workstation CD (`\MIPS`, with function names
from the CD's `SUPPORT\DEBUG\MIPS\SYMBOLS` files) shows the three stock
port libraries honour it (observed; addresses are image addresses at
each file's preferred base `0x10000`):

- `VIDEOPRT.SYS` `pVideoPortGetDeviceBase` (`0x13708`): after the
  `HalTranslateBusAddress` call at `0x137c8`, `0x13880` tests bit 0 of
  the returned address space and, when set, branches past both the
  `MmMapVideoDisplay` call (`0x138b4`) and the `MmMapIoSpace` call
  (`0x138e4`), returning the translated value. `VideoPortMapMemory`
  (`0x139a4`) takes that path for system-space mappings.
- `NDIS.SYS` `NdisMapIoSpace` (`0x1f964`, also reached from
  `NdisMMapIoSpace`): after `HalTranslateBusAddress` at `0x1fed4`,
  `0x1fefc` branches on a non-zero address space past `MmMapIoSpace`
  (`0x1ff14`) and stores the translated low word (`0x1ff28`).
- `SCSIPORT.SYS` `ScsiPortGetDeviceBase` (`0x10610`): after
  `HalTranslateBusAddress` at `0x10650`, `0x10668` branches on a
  non-zero address space past `MmMapIoSpace` (`0x10680`) and returns
  the translated low word (`0x106f0`).

`videoprt` tests bit 0; `ndis` and `scsiport` test for any non-zero
value. The HAL returns exactly 1.

The HAL then backs those pointers with wired TLB entries it writes
itself: large pages (the R10000 supports 16 MiB) with the uncached I/O
attribute. Every CPU writes the same set in `HalInitializeProcessor`.
Microsoft's own HALs raise CP0 Wired and write wired entries (`halfxs`
and `halflex` `HalpAllocateTbEntry`, observed), so this is established
practice, not a patch.

HAL-internal accesses keep using the KX window into uncached xkphys, as
NEC's `halr98b` does; they need no TLB entry.

### 3.2 The wired-entry budget

What the kernel leaves (observed on IP27, build 1381): Wired = 5.
Entries 0 and 1 are the kernel's own. The kernel rewrites entry 2 on
every context switch, and `MmMapVideoDisplay` rewrites entry 3 for any
video mapping over 64 KiB. Only **entry 4** is free; before the IP27 HAL stopped patching the kernel it held the
HAL's port-I/O pair at `0xffffc000`. `KiFlushRandomTb` (kernel
`0xaf294`) flushes from Wired upward, so `KeFlushEntireTb` and
`KeFlushCurrentTb` never touch entries below Wired. `KiFlushFixedTb`
(`0xa08ec`) flushes below Wired and was seen called only from kernel
startup.

The HAL already raises Wired, temporarily: its page-flush window maps
the page being flushed at the index Wired names, so it raises Wired by
one for the operation and restores it (observed fix on IP27 and the
Indy; before it, 9 of 64 Origin 200 boots stopped with bug check 0x50).

What the patch-free IP27 design needs, per CPU:

| Use | Entries | Note |
|---|---|---|
| Port-I/O pages for stock miniports | entry 4, as now | or folded into the small-window page below, since I/O-mode device windows lie inside the Bridge small window |
| Bridge small window (registers, config space, device windows), 16 MiB | half a pair | one per Bridge: the Origin 200 has one; an Origin 2000 with an XIO PCI carrier has two |
| RAD4 BAR2 through the big window, 16 MiB | half a pair | only with RAD4 |
| Page-flush window | 1, transient | raised and restored around each page operation |

One pair maps two 16 MiB pages, so the Origin 200 with RAD4 needs the
Bridge small window and a BAR2 slice. Each extra Bridge adds half a pair.
Built (section 3.6): entry 4 is retyped to such a pair and Wired stays 5 (6
during a page flush). Observed on the Origin 2000 with the PCI carrier and a
RAD4-KM on it (2026-11-25): the HAL maps three pages in two entries (4 and 5)
and Wired is 6.

What raising Wired costs:

- **Fewer random entries.** The R10000 has 64 entries; at Wired = 5
  there are 59 for `tlbwr`, at 6 there are 58 (about 1.7 percent fewer
  per extra entry, by division, not measured as a slowdown). The
  R4000-class CPUs have 48; the Indy and O2 HALs raise Wired only
  transiently.
- **The HAL owns their consistency.** Because `KiFlushRandomTb` skips
  them, no kernel flush clears a stale HAL entry. When a BAR moves or a
  window is retargeted, the HAL must rewrite the entry on every CPU
  itself (it already does this by IPI for the port pair).
- **Startup order.** `KiFlushFixedTb` would clear the HAL's entries if it
  ran after `HalInitializeProcessor`. Section 3.6 shows it runs before, on
  every processor.
- **The page-flush index moves up.** It must always be the index above
  the HAL's permanent entries; the `wired` module owns both, so no
  caller computes an index.

### 3.3 What goes away

Removed from the IP27 HAL (section 3.6): the refill rewrite
(`ip27/hal/src/refill.rs`) and its bit-35 tag, and the `KeFillLargeEntryTb`
stub. The stub was the most fragile code in the tree: the routine is not
exported, so it depended on fixed internal addresses in build 1381's
uniprocessor and multiprocessor kernels separately (observed).

### 3.4 What it costs, and what stays unknown

- **User-mode device mappings stop working.** `VideoPortMapMemory`
  with a process handle goes through `ZwMapViewOfSection`, which builds
  ordinary page-table entries (observed). DirectDraw/DCI-style user maps
  of the framebuffer fail; our miniports decline them.
- Any driver that calls `MmMapIoSpace` without checking AddressSpace
  breaks. `serial.sys` and `vga.sys` are unchecked.

The csrss mapping question, the source of the virtual addresses and the
desktop path without the patch were open here and are settled in section 3.6.
Old text: `git show 5e1f9a9323e1:docs/plans/replan.md`.

### 3.5 What minimal mechanism may remain

Superseded by ruling 5: the IP27 HAL keeps no refill extension and no
opt-in, and a stock consumer that needed real page-table entries has not
turned up. Old text: `git show 5e1f9a9323e1:docs/plans/replan.md`. The Indy, O2 and
Octane need nothing: their devices sit inside KSEG1.

### 3.6 What removing the IP27 kernel patches settled (2026-11-24)

The IP27 HAL now patches nothing. Observed on the four Origin desktop
checks (QEMU `sgi-origami` `fcb8415d77e`; origint notebook, 2026-11-24):

- **Virtual-address source (ruling 6).** At `HalInitSystem` phase 1 the
  HAL maps 64 MiB less 4 KiB with `MmMapIoSpace`, keeps the 32 MiB-aligned
  half and returns the rest with `MmUnmapIoSpace`. The pool had room on
  128 MiB and 256 MiB guests, and the range came back at `0xf6000000` on
  both kernels, one and two nodes.
- **Entry 4 is retyped, Wired stays 5.** One 16 MiB page onto the Bridge
  small window; the odd page is left for a second Bridge or RAD4's BAR2.
  The count per configuration is in the OrigiNT design, section 4.3(b).
- **Start-up order.** On every processor the kernel's `KiFlushFixedTb`
  runs before the HAL writes its entry, and nothing else writes entry 4
  afterwards. `HalInitSystem(1)` runs on each processor, not only the
  first (the first version reserved a second range on processor 1 and the
  multiprocessor boot died).
- **`MmMapVideoDisplay` never runs** (entry 3 is written once, by the
  start-up flush): `videoprt` takes the address-space path.
- **The csrss question.** No write maps a user address to a valid page of
  the Bridge small window, in the old HAL or the new one, over a full boot
  to the desktop. The frame-buffer mappings were system-space ones.
  DirectDraw-style user maps were not exercised.
- Still unverified: `serial.sys` at run time. A second Bridge (the Origin 2000's PCI carrier) is observed with a RAD4-KM on it (2026-11-25); its interrupts, DMA and a second card are not. `ndis.sys`
  ran with a returned address space (`ioc3net.sys`: `NdisMMapIoSpace` took the
  HAL's pointer, observed 2026-11-24). The big-window route for RAD4's BAR2 was built afterwards and runs the Origin 200 desktop (design 4.8).
- **Second node's memory (2026-11-25).** On the two-node Origin 2000 `ntarc` offers node 1's RAM at 4 GiB and the HAL
  maps bus-master DMA to it through the Bridge's 128 translation entries (design 4.7), which are the map registers.
  Observed: NT reports 128 MB with 64 MiB a node, and disk reads land in node 1 pages. Not exercised: transfers
  larger than a few pages, a full table, hardware.

## 4. Firmware: the authentic route per machine

The firmware story is [authentic-firmware](../designs/authentic-firmware.md), and it leads
this plan. The order is the owner's direction of 2026-11-26 (ruling 27), and every route uses a
real hardware mechanism:

1. **The primary route, per machine.**
   - *Origin 200, 2000, 300 and 350 (chain loader).* The stock PROM does its own set-up and menu and
     boots a small big-endian shim from a disk's volume header, as it boots `sash`. The shim does what
     SGI's flash tools do: it writes a dual-order boot block and our little-endian entry into the
     PROM flash, clears bit 15 of the mode word at flash `+0x64`, and cold-resets. That the hardware
     replays the mode word is inferred (QEMU commit `9da262fdc5c`, landed, models it). The CPU comes up
     little-endian into our entry, which runs devarc's front-end and then the layer. Setting bit 15
     and resetting returns to IRIX. Design: [chain-load](../designs/chain-load.md).
   - *Indy.* The stock PROM on a modified PROM chip carrying the 25-word hook (ruling 11 as
     amended), a big-endian stub from the volume header, and the real EEROM write and `WR_ST`.
     Built on iris.
   - *O2 and Octane.* The stock big-endian PROM cannot run on a little-endian CPU, so the route is
     a CPU module whose mode PROM says little-endian (QEMU's `big-endian=off` at power-on models
     that variant) and our 1:1 rebuilt PROM built little-endian with the ARC layer inside. The O2
     does this today on the R5000 module (`o2-prom-desktop`). The Octane's has the same shape and
     is not started.
2. **devarc at the reset vector is bootstrap and a proving tool**, not the route. It runs in place
   of the PROM and uses emulator properties (`x-cpu-byte-order`, `x-restart-entry`, `big-endian=off`).
   It proved the layer and each HAL, and each front-end retires as its machine's route in 1 lands.
   The Octane keeps it until then.
3. **Rebuilt PROMs for the Indy and the Origins follow** as the ladder's later steps, each a 1:1
   Rust rebuild of the stock PROM proven by device-request traces, a little-endian build of
   it, the ARC layer (section 4.1) in its image, and the hardware's own reset latch modelled. IP27
   and IP35 are in progress.

The design carries the per-machine steps, tests, model requirements and the numbered requests to
the reverse-engineering effort.

| Machine | Byte-order source | Software can change it? | Rebuilt-PROM route (the ladder's later steps; the primary route is above) |
|---|---|---|---|
| Indy, Indigo2, Indigo (IP24/22/20) | CPU-board serial EEPROM, read by MC | Yes: the stock PROM's own flip routine (XOR `0x8400` into word 0, restart with `WR_ST`) (established; observed in shipped PROMs) | Rebuilt PROM that flips itself little-endian, then the ARC layer. Primary route today: the stock PROM with a reset-path word and a 24-word hook (a modified PROM chip), then a big-endian stub. The stub alone is not enough: the stock PROM tests Config bit 15 first and flips back, so the hook stays until the rebuild (established) |
| O2 (IP32) | Serial mode ROM on the CPU module, read by CRIME | No (established for R10000; inferred for R5000) | Rust rebuild (91 of 91 modules; the dead 91st is checked under Unicorn only), built little-endian, with the ARC layer. The little-endian mode ROM is a declared module population (QEMU's `big-endian=off` at launch, never a run-time flip) and is the primary route: `o2-prom-desktop` is the O2's primary check. CRIME/MACE/GBE little-endian behaviour is unknown. Proving path: `ntarc` as the whole flash image (`o2-desktop`) |
| Origin 200/2000 (IP27) | Unknown (trace done: the PROM compares Config with the flash word at `0x64` and never supplies it) | Only if the Hub replays the flash word (unknown) | Rebuilt IP27 PROM (equal to stock through slice 5 and to the last CPU PROM console line in slice 6, [program.md](program.md) G3), little-endian word and a dual-order reset vector, then the layer. Proving path: `ntarc` in flash and `x-cpu-byte-order` |
| Origin 300/350, Fuel, Tezro (IP35 family) | Unknown. `setmodebits` accepts any word and says "reset required", which favours replay (inferred); Fuel refuses it | Possibly | Same shape as IP27 |
| Octane (IP30) | HEART drives it; no known byte-order bit | No known route | Steps 1 to 3 are authentic, with a little-endian module variant as for the O2 (not started). The low-RAM alias stays emulator-only (ruling 15). Proving path: devarc at the reset vector |

The byte-order trace the earlier plan asked for is done
([byte-order-reset-ip27-ip35](../research/byte-order-reset-ip27-ip35.md)). It left the Origin source
unknown, and the open questions are requests RE-6 to RE-9 in the design.

Every PROM and firmware rebuild, its state and its next step, and the design gaps found across the program, are in
[prom-rebuilds](prom-rebuilds.md). The owner's goal of one PROM that starts IRIX or NT is the design's
[dual-boot section](../designs/authentic-firmware.md#11-dual-boot-prom).

### 4.1 The NT ARC stage

Whatever starts the CPU little-endian, NT's loaders need an ARC
interface. It is step 3 of the ladder: a layer added to the little-endian PROM build
behind a build option, not a replacement PROM, shared across machines with per-board
configuration trees. On the Indy and the Origins the same layer is staged by the chain loader
from a volume header and reads NT's own MBR disk itself. devarc's reset-vector front-end is
the bootstrap that stood in for both. The call list comes from the Jazz trace comparison
(`docs/research/arcs-vs-nt-arc.md`), reviewed twice
(`docs/research/review-arcs-vs-nt-arc.md`). The second review rechecked the
counts below against the raw trace logs and the shipped images.

- 19 vector entries that NT's `osloader`, `setupldr` and `arcinst`
  call in the trace; 11 unchanged from ARCS, 7 changed, 1 new. The
  firmware itself also implements Load, Invoke and Execute, which all
  three change, and keeps a working Restart, which `setupldr` calls on
  an error path.
- FAT, ISO 9660 and MBR partition reading.
- ARC 1.2 component and memory-descriptor numbering, console FileIDs 0
  and 1 pre-opened, `0x9b` input, SGR colour, little-endian image
  loading.
- The machine's environment store (section 4.2).
- A configuration tree with real adapter, disk, CD-ROM, display,
  keyboard and mouse nodes. The Origin 200 and O2 Setup runs use such trees ([shared notebook](../notebooks/shared.md)).

### 4.2 One environment-store model

The three machine designs already agree, and this plan adopts their
model: each machine has **one persistent store, and both the ARC stage
and the HAL read and write it directly** through the same chip-crate
code. `HalSetEnvironmentVariable` never calls the firmware's
`SetEnvironmentVariable` vector, because by then the kernel has reused
firmware memory (windo2 design; NT's setup writes boot variables
through the HAL, observed in the Jazz trace).

| Machine | Store | Names with no native field |
|---|---|---|
| Origin 200/2000 | the M48T35 NVRAM's PROM environment, with its checksum recomputed (OrigiNT design section 4.10) | `COUNTDOWN`, `FWSEARCHPATH`, `LASTKNOWNGOOD`, `LOADIDENTIFIER` go in a small file on the system partition |
| O2 | the flash `env` segment, rebuilt and reprogrammed in 256-byte pages (windo2 design) | none: the pool holds any name |
| Indy | an NT block in a FirmwarePermanent page, seeded from a file on the volume-header disk; the PROM's own block is never written (windy design) | all of NT's names; a power cycle returns to the seeded file |

The Indy HAL has both calls over its NT block. The Origin 200's
HAL keeps the boot variables in the PROM's NVRAM ([setup probe, section 7](../research/setup-unattended-probe.md#7-the-origin-200-through-ntarc-setup-to-the-desktop)).

### 4.3 Two-node Origin

Boot-master election, NASID numbering, memory placement and the
configuration data are firmware duties on real machines. The plan puts
them in the firmware; the HAL consumes the result.

## 5. NT Setup

Setup runs unattended to the installed desktop on the Origin 200, the one- and two-node Origin 2000, the O2 and the Indy
(`origin200-setup`, `origin2000-setup`, `origin2000-mp2-setup`, `o2-setup`, `indy-setup`; [program.md](program.md), W5). The route:

- Setup chooses the HAL by matching the ARC root identifier against
  `[Map.Computer]` in `TXTSETUP.SIF` (observed matching rules). No stock
  pattern matches `SGI-IP22`, `SGI-IP27` or `SGI-IP32`.
- OEM drivers reach Setup by floppy or by OEM preinstall
  (`winnt.sif` with `OemPreinstall=Yes` and a `txtsetup.oem` under
  `$OEM$\TEXTMODE`). None of these machines has an ISA floppy, so
  preinstall from the CD is the recommended route. That MIPS `setupldr`
  reads `winnt.sif` from a CD boot was software expectation, from strings
  only; the Jazz probe confirmed it (observed, [probe](../research/setup-unattended-probe.md)).
- One OEM set per machine family, keyed to the ARC identifiers.
  Microsoft's `TXTSETUP.SIF` stays unedited.
- An ISP1040 node whose identifier contains `QL10WNT` gets stock
  `ql10wnt` detected with no new lines (established).
- `HalSetEnvironmentVariable` must write the store of section 4.2, or
  Setup cannot write its boot entry (inferred).

Jazz-installed disks stay as a development shortcut until Setup works
on a machine, then that machine's tests switch to Setup-made disks.

### 5.1 Licensing of redistributed CD contents

OEM media built by G would carry Microsoft files (the loaders, the
kernel, stock drivers) next to ours. We do not redistribute them. The
CD-preparation tool takes the user's own NT 4.0 CD and writes the OEM
additions either into a private copy of it or into a separate image
(ruling 16); published artifacts contain only our HALs, drivers,
`txtsetup.oem` and `winnt.sif`. The same rule covers Jazz-made disks
and check files: screenshots and transcripts may be published, disk
images may not.

## 6. Per-machine target configurations

| Machine | CPU, firmware | Storage | Display | Input | Network | Status |
|---|---|---|---|---|---|---|
| Origin 200 | R10000 family; stock PROM plus chain loader (primary), ARC stage at reset (proving), rebuilt PROM (later) | ISP1040, stock `ql10wnt` | RAD4 in a PCI slot | IOC3 PS/2 | IOC3 Ethernet | first product target |
| Origin 2000 | as above, two nodes | BaseIO ISP1040; `isp` for others | RAD4-KM in the XIO PCI carrier (ruling 7) | IOC3 PS/2 (ruling 8); the RAD4-KM's DUART is an acceptable alternative | IOC3 Ethernet | the carrier is in QEMU's catalogue (slots `io2-pci-0` to `io2-pci-2`, commit `017bd61a8a8`, landed on `sgi-origami`); both Origin 2000 desktop checks run on it (observed, 2026-11-25) |
| Origin 2000 / Onyx2, later | as above | as above | IMPACT, then InfiniteReality | per ruling 8 | IOC3 | after `xio` and Origin 200 |
| Indy / Indigo2 | R4x00/R5000; stock PROM on a hooked chip, stub, ARC stage | WD33C93A | Newport | 8042, stock `i8042prt` | Seeq 8003 | iris only; QEMU has no Indy |
| Indigo | R4000; as the Indy | WD33C93 | as fitted | Z85C30 | Seeq | later |
| O2 | R5000/R10000; little-endian module, Rust PROM rebuild with the ARC layer (primary: `o2-prom-desktop`; the R10000 module too, `o2-r10000-prom-desktop`) | AIC-7880, stock `aic78xx` | GBE | MACE PS/2 | MACE Ethernet | reaches the desktop and pings both ways on the O2 QEMU branches |
| Octane | R10000 family; ARC stage at reset (proving), little-endian module and PROM rebuild (primary, not started) | ISP1040 | RAD1, IMPACT | IOC3 PS/2 | IOC3 | emulator only: RAM starts at `0x20000000` with only a 16 KiB window at 0 (established), so NT runs on QEMU's bank wrap (ruling 15). Reaches the desktop on `octane` and `octane2` with QEMU's VGA card as a fixture |
| Origin 300/350, Fuel | R14000/R16000; stock PROM plus chain loader (primary), ARC stage at reset (proving), rebuilt PROM (later) | ISP12160 via `isp` | as fitted | IOC3 or IOC4 PS/2 | IOC3 / BCM5701 | Origin 300, Origin 350 and Fuel reach a logged-in desktop through SGI's stock PROM and the chain loader on QEMU ([program.md](program.md), milestones of 2026-11-28) |

## 7. What stays emulator-only, and why

- **`x-cpu-byte-order` / `x-restart-entry`** on IP27, IP35 and IP30, the proving path's
  restart (the chain loader's is a modelled cold reset, not these), until hypothesis B is shown for IP27/IP35. No guest-writable trigger,
  because that would invent hardware.
- **Octane entirely**: no known byte-order source, and the HEART low-RAM
  alias NT needs is a non-hardware property.
- **The O2's little-endian chipset lanes**, including the PCI lane mode
  now on the O2 branch: what CRIME, MACE and GBE do for a little-endian
  CPU is unknown, and CRIME's revision history lists "Remove Support for
  Little Endian".
- **Little-endian register lanes for Hub, Bedrock, HEART, CRIME and
  MACE** in the models are approximations without specification
  support.
- **Bochs VGA and `pcnet`/`tulip`**: test fixtures only.
- **devarc**, at the reset vector and in its RAM-disk mode: the bootstrap and proving tool on every machine.

### 7.1 Scaffolding to justify or retire

| Item | What it does | Plan |
|---|---|---|
| `tools/ntdisk` | copies files into, and sets registry values in, a powered-off Jazz-installed disk | retire per machine once G gives it Setup-made disks; until then it is the only way to install our HAL and drivers |
| `ip27/guest/hivepatch.py` and `bigdisk.sh` | set a registry dword in place (a `hivexsh` edit of the same key stopped the Indy with STOP 0x1E, cause unknown) and build devarc's RAM-disk layout | retire with Jazz-made disks; the STOP 0x1E is not chased, since Setup removes the need |
| Service edits on the Jazz install (`Ncr53c9x` ErrorControl 0, `Serial` disabled on the Indy) | hide drivers for hardware the machine lacks | disappear with Setup-made disks |
| Indy HAL raising Wired around page flushes | keeps the flush window's entry from being evicted mid-operation | **justified, kept**: the same practice as Microsoft's `HalpAllocateTbEntry`, not a patch of NT; it moves into the `wired` module so the Indy, O2 and IP27 share one implementation |
| devarc front-ends at the reset vector (`ip27`, `ip35`, `ip30`, `o2`) | start NT in place of the PROM, with an emulator byte-order property | **retired** per machine as its primary route's desktop check goes green (section 4); the Octane's last |
| IP27 refill rewrite and `KeFillLargeEntryTb` stub | the only kernel patches | **retired** (section 3.6) |

## 8. Keeping it working while it moves

**Migration rule.** The three working desktops (Indy on iris, Origin
200 and one-node Origin 2000 on QEMU) stay green on every merge while
crates move. A crate move lands only when the regression matrix below
passes on it; a move that breaks a machine is reverted, not fixed
forward. The O2 joins the rule when it first reaches a desktop.

**Regression matrix.** Each row is one boot, run by the existing
launchers with a wall-clock cap, compared against a named check file
(the first deliverable of the chip crate split): a serial transcript with required
marker lines in order (HAL banner, `Version 4.0 (Build 1381)`, driver
load lines) and a screenshot crop hash at the logon or desktop.

| Machine | Emulator | Boot | Check file | When |
|---|---|---|---|---|
| all | host | `cargo test` in each crate, with recording backends | unit tests and the MMIO lint | every commit |
| Indy | iris | Jazz-made disk, WD33C93, Newport | `indy-desktop` | every merge |
| Origin 200 | QEMU | Jazz-made disk, `ql10wnt`, RAD4 under `rad4.sys` | `origin200-desktop` | every merge |
| Origin 200 | QEMU | as above plus `ioc3net.sys`, ping both ways on a tap device | `origin200-net` | every merge |
| Origin 200 | QEMU | multiprocessor kernel, two CPUs | `origin200-mp-desktop` | every merge |
| Origin 2000, one node | QEMU | as Origin 200 | `origin2000-desktop` | every merge |
| O2 | QEMU (O2 branches until they land) | `aic78xx` disk boot | `o2-ntdll` | every merge |
| O2 | QEMU (O2 branches until they land) | NT ARC stage, `aic78xx`, `gbe.sys`, `macekbd.sys` | `o2-desktop` | every merge |
| O2 | QEMU (O2 branches until they land) | as above plus `macenet.sys`, ping both ways on a tap device | `o2-net` | every merge |
| Origin 200 | QEMU | Setup from an empty disk, then the proof screens | `origin200-setup` | after G, nightly |
| Origin 2000, one node | QEMU | the same on the Origin 2000 | `origin2000-setup` | after G, nightly |
| O2 | QEMU (O2 branches until they land) | the same on the O2: stock `aic78xx`, `gbe.sys`, `macekbd.sys`; instruction counting for the flash model | `o2-setup` | after G, nightly |
| each machine | its emulator | 64 repeated boots | the same check file, 64 of 64 | before closing B, D, F and G |

## 9. Workstreams

Streams marked parallel need nothing from another stream to start.

**A. Crate restructure (parallel; prerequisite for B, C, D merges).**
First deliverable: the check files of section 8 for the three working
desktops and the O2's `ntdll.dll` stop, recorded from the current
branches, and an MMIO lint that fails if a machine HAL crate contains a
volatile access, an inline-assembly load or store, or a device address
literal. Then extract `hal-common` forwarders, `mips-cpu`, `mmio` and
the chip crates; switch drivers to the archive-member link and delete
every `#[path]` include. Acceptance: every row of the regression matrix
passes before and after; no driver contains a `#[path]`; the MMIO lint
passes on every machine HAL.

**B. Patch-free IP27 HAL (parallel with A, merges after it).**
Wired large-page entries, AddressSpace = 1, settle the virtual-address
source, delete the refill and large-entry patches, and update the
OrigiNT design section 4.8 for BARs larger than a device window
(section 2.5). Acceptance:
- the Origin 200 and Origin 2000 reach the desktop with the patches
  removed and `ql10wnt` booting from disk, on both uniprocessor and
  multiprocessor kernels;
- **the wired-entry count** is stated per machine configuration in the
  OrigiNT design and checked: a host test asserts Wired after
  `HalInitializeProcessor` equals the budget of section 3.2, and a
  `mips_tlb_write` trace shows no kernel write into a HAL index, no HAL
  write below index 4, and every HAL entry present on every CPU after
  the kernel's last `KiFlushFixedTb`;
- the csrss mapping question answered by a trace.

**C. Chip-named drivers (after A).**
Rename and rehome existing drivers; merge `originkbd`/`o2kbd` into the
`ps2` family. Then new: RAD4 miniport (needs H's big-window or
placement work, ruling 9 and B's wired mapping), IOC3 Ethernet, MACE
Ethernet, `isp` with ISP12160. Acceptance:
- display: a QEMU or iris run reaching the desktop on that device,
  matching a check file crop (RAD4 at 1280x1024x32);
- network: TCP/IP gets onto the disk by installing it on the Jazz
  machine with its SONIC adapter and a static address, then rebinding it
  to the new adapter's service with `ntdisk` (inferred to work, not
  run); after G it comes from `winnt.sif`'s network section. Pass is 10
  of 10 ICMP echo replies to a ping from the host to the guest through
  the emulator's network backend, and 10 of 10 the other way (met on the Origin 200 and the O2, section 2.3);
- serial: stock `serial.sys` against the IOC3 and MACE UARTs, with the
  emulator's serial port joined to a host socket. A 4 KiB pattern file
  sent by `copy file com1` arrives byte-identical on the host at 9600
  and at 115200 baud, and a host-sent file read by `copy com1 file`
  matches its hash. If `serial.sys` cannot drive a UART, the result
  records why and an own driver is scheduled.

**D. NT ARC stage (parallel; the ARCS comparison in section 4.1 has
had its second review).** A product ARC stage independent of
devarc, with the section 4.1 list and real configuration trees. It is the
layer behind the chain loader, inside the rebuilt PROMs and,
until each machine's route lands, a stand-alone front-end at the reset vector,
which is bootstrap and proving only. On the Indy it already runs after the stock
PROM and hook start the CPU little-endian. Acceptance: stock `osloader` boots an
installed disk on the Origin 200 and the Indy through it, with devarc absent
(met, in the reset-vector form on the Origin 200). The O2's front-end does the same
on QEMU (`o2-desktop`), reading its disk through the AIC-7880.

**E. Byte-order trace (parallel, small, first).**
Trace the shipped IP35 `setmodebits` writer and the IP27/IP35 reset
paths. Acceptance: a graded datasheet entry saying which agent drives
the mode bits at reset, or that it remains unknown, and the resulting
choice of Origin firmware route.

**F. Authentic firmware per machine (parallel; the Origin chain loader is L).**
Indy: stock PROM plus hook, with the ARC stage from D (met on iris). O2: the
little-endian Rust rebuild with the layer inside, the primary route
(`o2-prom-desktop` on the R5000, the primary check, and `o2-r10000-prom-desktop`).
Octane: the same shape, not started. Origin: the rebuilt CPU PROMs (IP27 and
IP35 in progress) are the later rung after L.
Acceptance per machine: from emulator power-on, with devarc absent from
the image, the machine reaches the logon screen and matches its check
file in 10 of 10 boots; `HalReturnToFirmware(Reboot)` returns to the
firmware and boots again; a boot variable set from NT survives the
restart; and a committed divergence list names every way the firmware
differs from SGI's, each rated.

**G. Setup (after D; Origin 200 first).**
1. **Blocking first step: the Jazz probe.** On QEMU's `magnum`, boot
   `setupldr` from a CD image carrying `winnt.sif` with
   `OemPreinstall=Yes` and a `$OEM$\TEXTMODE\txtsetup.oem` naming a
   marker driver. Pass: text setup loads the marker driver with no key
   pressed. Nothing else in G starts until this answers.
2. Not needed: step 1 passed, so neither the floppy-class fallback nor a private
   CD copy with an edited `TXTSETUP.SIF` (which would have needed the owner, ruling 16) was taken.
3. CD-preparation tooling adding `$OEM$\TEXTMODE` and `winnt.sif`; the
   IP27 OEM set; `HalSetEnvironmentVariable` against the store of
   section 4.2 (replacing the IP27 HAL's `EIO`); a reset into autoboot.
   Acceptance: on an empty disk, `arcinst` makes the system partition,
   text setup names our HAL, GUI setup completes and `origin200-setup`
   matches.
4. Then the Indy (its `HalSetEnvironmentVariable` already writes its
   FirmwarePermanent block; it needs iris CD-ROM support from H), the O2,
   and the Origin 2000.

   Status: the Jazz probe passes ([probe](../research/setup-unattended-probe.md), 2026-11-24). Unattended text mode needs a local source on the
   target disk (`\$WIN_NT$.~LS` with `\MIPS`, `KBDUS.DLL` and `\$OEM$\TEXTMODE`, plus `[data] MsDosInitiated = "1"` in `winnt.sif`): without it
   the partition-selection code reads a NULL region and stops with 0x3B, so step 3's tool also stages that tree. Setup now runs on the Origin 200,
   the Origin 2000 (one and two nodes), the O2 and the Indy ([program.md](program.md), W5). Text-mode Setup on the Origin 200, O2 and Indy
   uses a `G364` display stand-in that the loader forces ([shared notebook](../notebooks/shared.md), Setup fixes of 2026-11-26).

**L. Chain loader on the Origins (top priority, owner direction 2026-11-26).**
Boot the stock SGI PROM on the Origin 200, 2000, 300 and 350 through its own
set-up and menu to a big-endian shim on a disk's volume header. The shim writes a
dual-order boot block and our little-endian entry into free PROM flash, clears
mode-word bit 15 at `+0x64` and cold-resets, as SGI's flash tools do; our entry runs
devarc's front-end, then the layer. It reuses the Indy's pattern
([indy-firmware-handoff](../designs/indy-firmware-handoff.md)), with one shared
chain-loader crate; design in [chain-load](../designs/chain-load.md). The flash
write is software, and that the hardware replays the mode word is inferred (QEMU
commit `9da262fdc5c`, models it). Acceptance per machine: the desktop check reached from the
stock PROM (the `prom-desktop` checks), after which the reset-vector
check retires. Nothing here needs hardware.
Status ([program.md](program.md), W2): the shared crate, the flash module (`crates/nodeflash`, host-tested
against a model of the part with power-loss faults), the volume-header disk tool and the shims are built. On QEMU with commit `9da262fdc5c`'s replay and
commit `26d07c743ec`'s lane-neutral boot block, the `*-prom-desktop` checks reach the desktop for the Origin 200 (also two processors), the Origin 2000
(also two nodes), the Origin 300, the Origin 350, the Fuel and the one-processor Tezro. Not done: a hardware answer to whether a Hub reset replays
the other node's flash word ([chain-load risk 13](../designs/chain-load.md#7-risks-and-unknowns)), the multiprocessor Origin 350 and Tezro, hardware, and retiring
the reset-vector checks (the program plan keeps them as bring-up checks).
The risks, among them that the layer must cross the Hub reset in RAM on the Origin 200
(the stock payload leaves 8,752 free flash bytes; the Origin 300's layer waits in its flash tail instead), are in
[chain-load](../designs/chain-load.md#7-risks-and-unknowns).

**H. Emulator model gaps (parallel; QEMU and iris repositories).**
- QEMU: no Hub change for RAD4's BAR2 (section 2.5). RAD4 and RAD4-KM on the
  Origin 2000 in the PCI Carrier Assembly at IO2: QEMU commit `017bd61a8a8` (landed on `sgi-origami`) added the
  catalogue slots `io2-pci-0` to `io2-pci-2` and the big-window qtests (origint notebook,
  2026-11-24). The O2 work on the O2 session's branches, to land on
  `sgi-origami`: the little-endian PCI lane mode (`62f487200a9`), the
  second SCSI target and CD, and the AIC-7880 scatter-gather fix.
- QEMU, O2: CRIME CONTROL bit 11 (cold reset) is ignored on `sgi-origami`; the fix is `b86d773cbce` on `o2-crime-reset-20261126`, folding into QEMU commit `f55a3cfcce1`. Until it lands
  `devarc/run-qemu.py` resets the O2 itself when the stage has not restarted after the HAL's cold-reset line (labelled in its output); delete that when QEMU commit `f55a3cfcce1` (the O2 series) is in the build.
  The AT29C040A model ends a byte load on guest events, not a timer, so `o2-setup` runs without `-icount`.
- QEMU, merged: the IP35 and Octane byte-order groundwork in commit `e5dd758b28e`
  (Octane low-memory bank wrap and byte order), `af6cbf95158` (IP35 byte order)
  and `d48d8dabc8b` (XBridge little-endian).
- IOC3 Ethernet: QEMU's model is reviewed and has DMA and a network
  backend; it needs a qtest showing frames transmit and receive with
  the Bridge in little-endian mode before C's IOC3 driver relies on it.
- iris: the Indy's SCSI CD-ROM works (a CD at SCSI id 4 reads, and MODE SELECT sets 2048-byte blocks), and the little-endian BadVAddr
  fault that stopped Indy Setup is fixed (windy notebook; `indy-setup` passes, [program.md](program.md), W5).
Each QEMU change lands with its manual-page update and qtests.

**I. Later heads (after B and the `xio` crate).**
IMPACT on the Origin 2000, then InfiniteReality. Acceptance per head:
the Origin 2000 reaches the logon screen with that head as the only
display, at 1280x1024 (8-bit indexed for IMPACT), matching a check file
crop in 10 of 10 boots; for InfiniteReality the HAL log also names the
user-supplied IRIX image the microcode came from and its checksum.

**J. IP35 HAL (after A and B; follows `docs/designs/ip35-nt-platform.md`).**
Status ([ip35 notebook](../notebooks/ip35.md), [program.md](program.md), W7): `crates/bedrock`, `ip35/hal` and the `ip35` front-end of `ntarc`
run NT on QEMU. The Origin 300 reaches a logged-in desktop through a Cad Duo keyboard (the Origin 300 has no PS/2 ports) or through
[`usbohci.sys`](../designs/nt4-usb.md) (`origin300-usb`), the Fuel boots from its onboard ISP12160 under `ql12160.sys`, and the Origin 350 and
one-processor Tezro reach desktops through the chain loader. The multiprocessor Tezro and the Onyx 350 are designs
([ip35-family](../designs/ip35-family.md)). The front-end starts NT at the reset vector, which is the proving path; the primary route is the chain loader (L).
`hal-ip35` over the `bedrock`, `bridge` (XBridge and PIC revisions),
`ioc3` and `ioc4` crates, reusing B's wired-entry and AddressSpace
mechanism. [ip35-family](../designs/ip35-family.md) has the per-machine differences, gaps and first proofs. Acceptance: the design's milestones 1 to 6 (image shape,
start, clock and restart, model assumptions, disk through `ql10wnt` on
head E, then console, keys and logon), with C's `isp` miniport for
milestone 7.

**K. Octane HAL (ruling 15 approved the low-memory alias, emulator only;
follows `docs/designs/octane-nt-platform.md`).** Status ([octane notebook](../notebooks/octane.md), [program.md](program.md), W7): `crates/heart`, `crates/ds1687`, `ip30/hal` and the `ip30` front-end of `ntarc`
reach the desktop on QEMU's `octane` and `octane2` (`octane-desktop`, `octane2-desktop`). The stage replaces the PROM at the reset vector, not the stock-PROM
netboot hand-off the design describes. That is the proving path; the primary route is the little-endian module variant and a rebuilt PROM, as for the O2 (not started).
The notebook records which of the design's milestones are shown; the display is a fixture in the onboard Bridge, there is no network, and QEMU has no HEART cold reset. `hal-ip30` over
`heart`, `bridge`, `xbow` and `ioc3`; devices sit inside KSEG1, so none
of B's wired entries or the refill extension apply. Depends on QEMU commit
`e5dd758b28e`, merged. Acceptance: the design's milestones 1 to 7 (alias qtests, image
shape, handover, clock and restart, `ql10wnt` disk boot, console and
keys, logon through the VGA fixture in the PCI module). It is labelled
emulator-only everywhere it is reported.

## 10. Owner decisions

The 23 questions this section listed, with their options, were answered by the rulings of section 10.1 under the same numbers (rulings 16 and 23 are deferred).
Old text: `git show 5e1f9a9323e1:docs/plans/replan.md`.

### 10.1 Decisions of 2026-11-23

1. Crates take plain chip names (`bridge`, `ioc3`, `hpc3`, ...).
2. Drivers are named after their device in 8.3 form, as Microsoft named its own (`ql10wnt`, `aic78xx`, `i8042prt`): `rad4.sys`, `gbe.sys`, `newport.sys`, `wd33c93.sys`, `seeq8003.sys`, the `ioc3` family (`ioc3kbd`, `ioc3ser`, `ioc3net`), `ql12160.sys` beside Microsoft's `ql10wnt.sys`. The owner named the IP35 drivers `ql12160.sys`, `bcm570x.sys`, `ioc4kbd.sys` and `ioc4ser.sys` and the USB host driver `usbohci.sys` (2026-11-26); other names stay open to correction.
3. One ARC identifier per board (`SGI-IP27` shared by Origin 200 and 2000).
4. Stock Microsoft drivers stay where they work.
5. The IP27 HAL drops the refill patch; user-mode device mappings are given up.
6. The HAL reserves its wired-entry virtual range through `MmMapIoSpace` at start-up.
7. Origin 2000 display: RAD4 in the XIO-PCI card cage.
8. Origin 2000 input: IOC3 PS/2 on an authentic BaseIO (IO6G); CADDuo and the RAD4-KM (PsiTech's own Origin 2000 card) are acceptable alternatives.
9. RAD4: QEMU already models RAD4 and RAD4-KM (runs PsiTech's IRIX driver on the Origin 200) and the Hub big windows; NT needs a `rad4.sys` miniport and a HAL that aims a big window at BAR2 as IRIX does. The spikes used QEMU's VGA.
10. The shipped IP35 `setmodebits` and IP27/IP35 reset-path trace is approved.
11. No hardware modification. Amended 2026-11-25: swapping socketed or plug-in parts is allowed (a programmed PROM chip on the Indy, an O2 CPU-module mode-PROM emulator such as the sdz-mods one), and board rework such as cutting traces or soldering stays forbidden. Amended 2026-11-26: the Indy's and the O2's mode PROMs may be modded as sdz-mods did, which for the O2 means desoldering its soldered part (D-0010).
12. Indy: patch the stock PROM at load time. Amended 2026-11-26 (ruling 27): the same words in a modified PROM chip, which iris loads as its PROM.
13. Origin firmware: rebuild the IP27 CPU PROM first, the IO6 PROM after. Amended 2026-11-26 (ruling 27): the rebuilds come after the chain loader.
14. Two-node Origin: the rebuilt PROM elects the boot CPU and numbers the nodes.
15. Octane is emulator-only (QEMU commit `e5dd758b28e`).
16. Setup media: deferred.
17. Unattended Setup in tests.
18. Jazz-made disks retire once Setup works.
19. pcnet/tulip stay as test fixtures until IOC3 and MACE Ethernet drivers exist.
20. `framebuf.dll` everywhere for now. Amended 2026-11-27: superseded. Every head except the RAD4 gets its own display DLL on a shared platform, with a full OpenGL ICD ([D-0033](../decisions/D-0033-own-display-dll-per-head.md), [D-0036](../decisions/D-0036-full-opengl-icd-on-every-head.md)); the RAD4 stays on `framebuf.dll`.
21. InfiniteReality microcode: the model does not run microcode; a driver may load it as IRIX does and the model accepts it. Deferred with the board. Amended 2026-11-27: the same rule covers SGI's video format files, read from the user's IRIX media at run time ([D-0034](../decisions/D-0034-modes-from-cited-sources-and-run-time-video-formats.md)).
22. Uncached-accelerated frame-buffer entries: skipped; the emulator models no caches or bus timing, so it cannot be tested.
23. O2 module photograph: deferred. The goal is hardware-authentic models, not running on real hardware.
24. Driver sources (2026-11-24): the first reference for any chip is our reverse-engineering repositories (chips, kona, odsy, crime, gr2, gr4 and the others coordinated by the reverse-engineering effort), which are built from shipped binaries, drivers and specifications and already reviewed; facts they grade only from an emulator run do not count. Where they lack a chip, request the reverse engineering there rather than repeating it in a driver workstream. Beyond them, drivers are written from sources independent of our emulator models: other operating systems' drivers (OpenBSD and NetBSD, whose BSD-licensed code may be adapted with attribution; Linux, for facts only; SGI's and third parties' shipped IRIX drivers, read for behaviour, never copied), vendor datasheets and specifications, and SGI's PROM behaviour. QEMU and iris are test benches, not specifications: when a driver written from an independent source disagrees with a model, the model is checked against that source and fixed, not the driver bent to match. Writing a driver from our own model would only model the model.
25. Visual Workstation method (2026-11-24, VisWS port only, directory `visws`, project name vixnt): SGI's shipped `halborg` HAL, including its Microsoft-origin half where NT 4.0 and Windows 2000 need it, and SGI's display and OpenGL drivers are translated to Rust by the firmware route: shipped binary, then a spec in our words, then Rust. Raw decompiler output is never committed. The Visual Workstation loaders (`ARCLDR.EXE`, `ARCSETUP.EXE`) are Microsoft's x86-ARC builds of the standard OS and Setup loaders with two small SGI parts, so the XP loader takes only the SGI parts by this route and is otherwise written from public ARC and NT loader behaviour (2026-11-27). Ruling 24 still governs the MIPS ports.
26. Windows Research Kernel notes (2026-11-24, XP and XP x64 kernel-HAL contract only): a quarantined writer may read the WRK and write contract facts in our words (exports and imports, calling conventions, structure layouts, ordering requirements; no code, pseudo-code, comments or file structure). Drafts live in `docs/research/wrk-drafts/`, which implementers never open. A reviewer who has not read the WRK clears each note into `docs/research/xp-hal-contract/`, the only place implementers read. The writer never writes or reviews shoji code. Everyone else keeps the no-WRK rule.
27. Firmware order (2026-11-26). Every route uses a real hardware mechanism; no byte-order flip is an emulator approximation. The primary routes are: the Origins, the stock PROM and a chain loader that reflashes a dual-order boot block and clears mode-word bit 15 (replay inferred); the Indy, the stock PROM on a modified chip with the hook; the O2 and Octane, a little-endian module and our little-endian PROM rebuild with the ARC layer inside (O2 built on the R5000, Octane not started). devarc at the reset vector is bootstrap and a proving tool, retired per machine as these land. Rebuilt Origin and Indy PROMs follow the chain loader. Design: [chain-load](../designs/chain-load.md) and [authentic-firmware](../designs/authentic-firmware.md).
28. Crimson and Everest (2026-11-27). The Crimson (IP17) is not an Everest machine and has its own design ([crimson-nt-platform](../designs/crimson-nt-platform.md)); its codename is name pending. A headless Challenge or Onyx without graphics is accepted on a serial console plus a network logon ([sherpa](../designs/sherpa-nt-platform.md#81-proofs)). The Everest machines and the Crimson are on hold: reverse engineering and design only, no implementation.
29. PROM unpacker and host packer (2027-01-02). Hand-written MIPS assembly written from scratch is allowed specifically for our own shared PROM unpacker (`crates/prom-unpack/src/mips_core.S`); the Rust-only rule still applies to rebuilt SGI PROMs and all other crates. Packing for all SGI families moves to one unified Rust host tool (`tools/shoji-pack`).
