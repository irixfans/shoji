# The IP35 family after the Origin 300: Fuel, Origin 350, Tezro, Onyx 350

Status, 2026-11-30. Built and run on QEMU's `fuel`, `origin350` and `tezro-one-processor`, nothing on hardware: `shim status` on all three and `fuel-prom-desktop`, a logged-in desktop from the Fuel's onboard ISP12160 under the new `ql12160.sys` (section 10); the `pic` crate with its device windows, the `ioc4` console crate and the HAL over `pic`, with host tests (section 11); the chain-loaded stage's Origin 350 front-end with the little-endian PIC mode (section 12); NT on the PIC to the logon screen from the IO9's ISP12160 (section 13); `origin350-prom-desktop` and `tezro-prom-desktop`, desktops on one processor with the keyboard on the IOC4's PS/2 port under `ioc4kbd.sys` (sections 14 and 15); and `ioc4ser.sys`, a COM1 on the IOC4's UART 1 proved by its load-time loopback only (section 16). The Origin 300 reaches a logged-in desktop through SGI's stock PROM 6.210 and the chain loader on QEMU ([ip35 notebook](../notebooks/ip35.md#2026-11-26-chain-loader)). Failing now (notebook, 2026-11-29 and 2026-11-30; [Origin 350 status](../status/ip35-origin-350.md)): on QEMU `811656ae350` the Origin 350 stage finds no disk because the model exchanges the bytes of the ISP12160's DMA words (section 17); the Origin 350's multiprocessor desktop and network checks fail; a Fuel desktop run of 2026-11-30 reached the desktop but failed on the crop of System Properties' position. Not run: the two-PIC Tezro, the Onyx 350, VPro. This note says what it takes to repeat the Origin 300's route on the rest of the family, machine by machine. It does not repeat [ip35-nt-platform](ip35-nt-platform.md) (the Bedrock, XBridge and PIC facts, the HAL and driver designs) or [chain-load](chain-load.md) (the shim and flash). It adds the differences between the machines and the order of work.

Ratings are the six of QEMU's SGI manual pages: established, observed, software expectation, inferred, approximation, unknown. Every "observed" is a shipped binary, a public capture or an emulator run; nothing has run on hardware. QEMU and iris appear only as test benches and are never cited for what hardware does. Sources are keyed in [section 9](#9-sources-and-exposure).

## 1. Answer first

| Machine | I/O family | What is new against the Origin 300 | Smallest first proof |
|---|---|---|---|
| Fuel (IP34) | XBridge, same widgets 14 and 15 | A board row, one CPU, a real IOC3 keyboard, VPro on widget 13. Almost no new hardware logic | `fuel-prom-desktop`: the chain loader through PROM 6.210 to a desktop on QEMU's `fuel` |
| Origin 350 (IP53 or IP59) | PIC and IO9 | The whole PIC family: PIC register layer, IOC4 console and keyboard, onboard ISP12160 and BCM5701, up to four CPUs | The chain-loaded layer prints its banner on IOC4 UART 0 on `origin350`, then a disk |
| Tezro (IP53 or IP59) | PIC and IO9, a second PIC on two- and four-processor boards | As the Origin 350, plus VPro at widget 12 and the second PIC | Origin 350's proof repeated on `tezro-one-processor` |
| Onyx 350 | the Origin 350's module and IO9 | Bedrock at widget `0xb`, which the stage must read from the PROM's programming; a four-port USB card in the base module; graphics on XIO is outside this round (section 4.4) | `shim status`, then the Origin 350's desktop, on `onyx350,topology=onyx350-ip53` |
| Onyx4 | an Onyx 350 module plus a graphics brick | For the host, the USB card is the only keyboard path the guide gives; its ATI graphics has no NT path | After the Onyx 350 and the USB driver (section 7) |

Order: Fuel first (one new board row on a path that already runs), then Origin 350, then one-processor Tezro, then the two-PIC Tezro. The PIC step is the big one and is the existing [stage 3](ip35-nt-platform.md#1-scope-and-shape); this note adds nothing to its content, only the chain loader's effect on it (section 4.3). Before any of them, the cheapest run is `shim status` on each QEMU machine: it proves the stock PROM boots the shim and reads the flash and mode word, and needs no HAL or driver change.

Graphics is the part that does not carry over. The Origin 300 has no display head, so its desktop uses a QEMU VGA fixture. The Fuel and Tezro have VPro, and nothing is known about what the node reset does to it or about its byte order for a little-endian host (section 6). A desktop on real hardware needs the VPro driver; a desktop on the emulator does not.

## 2. What the Origin 300 route already gives, and where it is Origin 300 only

| Piece | Reusable as is | Origin 300 only today |
|---|---|---|
| Shim (`chainload/ip35`), flash module (`crates/nodeflash`), dual-order boot block, stub in sector 0 | yes: its README already names the family, but only the Origin 300 has run it. The 6.210 image is the same for the family (section 5) | the volume-header disk is read from the onboard SCSI id 2 |
| devarc IP35 front-end (`devarc/src/ip35.rs`) | the ARC calls, ECOFF loader, FAT and ISO readers, XBridge probe, ISP1040 and OHCI discovery | the name, `RAM_BYTES` 256 MiB, head E and F constants, `BOARD_KIND` 3, two processors read from the presence registers, the IOC3 at device 4 |
| HAL (`ip35/hal`) | Bedrock interrupts, clock, XBridge PCI, caches, DMA, restart | the Origin 300's `Board` variant and platform block version 4 with board kind 3 (the Fuel is kind 5, the PIC machines version 5 or 6 with kind 6; sections 10 and 11.1) |
| Drivers | stock `ql10wnt` with an ISP1040 in head E, `ql12160` for the onboard ISP12160, `ioc3kbd` (scans buses 0 and 1 for the first IOC3 that answers a keyboard reset), `usbohci` (the stage finds the controller by its OHCI class code), `ioc3ser`, `ioc3net` | `originfb` is a QEMU VGA fixture; the PIC machines add `ql12160`, `ioc4kbd`, `ioc4ser` and `bcm570x` (sections 4.4, 14 and 16) |
| Boot display | the `Head` trait and `Console` in `crates/hal-display` | the Origin 300 has no node, so it prints to serial only ([hal-boot-display](hal-boot-display.md)) |

## 3. Fuel

### 3.1 Facts

| Item | Value | Rating | Source |
|---|---|---|---|
| Board and class | `IP34`, part `030-1707-003` revisions F, G and H seen; the PROM calls its class `0x4000` and refuses `setmodebits` on it | observed | Tingo and sgi-sh captures; chips `platforms/ip35/boot-flash.md`; research note [byte-order-reset](../research/byte-order-reset-ip27-ip35.md) |
| Processor | one R14000A (500 or 600 MHz, 2 or 4 MB) or a 600 MHz R16000; no second-processor option | established (guide); observed (two captures) | Fuel guide, Launcher datasheet `ip34-fuel`, sgi-sh capture |
| Node | one Bedrock revision 2, XBow revision 2, two XBridge revision 2 heads at widgets 14 and 15, Bedrock at crossbar widget `0xa` | observed | Miod OpenBSD capture, Graphica PROM 6.211 capture |
| Memory | four DDR sockets in pairs, 512 MiB minimum, up to 4 GiB; a 512 MiB board lists software banks 0 and 1 at 256 MiB | established (guide); observed (inventory) | Fuel guide p. 60; Greiner post |
| PCI slots | four, on bus E (widget 14, 66 MHz, 64-bit, devices 1 and 2) and bus F (widget 15, 33 MHz); bus F's slot devices are 2 and 3 in some order | established (guide, speeds); inferred (devices) | Fuel guide pp. 28, 38 to 39; one real inventory |
| Onboard devices | on widget 15: ISP12160 device 1, IOC3 device 4, USB OHCI device 5. The same device numbers as the Origin 300's IO-8 | observed | Miod and Tingo captures, sgi-sh thread |
| USB part | Lucent `11c1:5802` on a revision G board, OPTi FireLink `1045:c861` on another capture and on a photographed revision B board | observed, two parts | Launcher research notes on public Fuel USB |
| Keyboard and mouse | PS/2 ports on the IOC3 | established | Fuel guide |
| Console | the lower connector, Serial 1, is IOC3 UART A | observed | OpenBSD `console=d` setup and a PROM 6.210 menu capture at 9600 baud |
| Clock | a DS1742W package on a revision B board; software reads it as a 32 KiB M48T35 layout at IOC3 byte bus 0, year base 1968; the fitted part is unknown | observed (package); software expectation (layout); unknown (part) | chips `platforms/ip34/system-timekeeper.md`, OpenBSD `dsrtc.c` |
| Graphics | VPro (V10 or V12) at widget 13 in 31 captures | established | odsy `devices/board/widget-placement.md` |
| Mode word | a real Fuel's `flash -o -f` printed `0x549baf85` for 800 MHz, 4 MB, machine type 2. The PROM picks its CPU-configuration row from the low nibble of a board word, which the PIMM probably supplies | observed (word); inferred (PIMM source) | chips `boot-flash.md`; Launcher datasheet `ip34-fuel` |

### 3.2 Gaps

| Area | Covered | Missing |
|---|---|---|
| Chain loader | shim, flash module, stub, record layout; `shim status` and the whole install and commit run on QEMU's `fuel` (section 10) | the fitted flash part and whether the CFI identify and sector layout match are unknown (chain-load risks 6 and 12); QEMU's answer is its own model |
| Stage | XBridge heads, ISP1040 probe in head E, OHCI, IOC3 UART; the board row (`fuel` feature: name, kind 5 and the onboard ISP12160 read through `qlogic-isp`); the processor count and RAM already come from the Bedrock's presence registers and the saved record | nothing known |
| HAL | everything the Origin 300 uses; `Board::Fuel` as board kind 5 in the unchanged version 4 block; the onboard head's pins on their own Hub levels (24 to 31) and bus 1 interrupt vectors | the real IOC3 clock part is unknown, as on the Origin 300 |
| Disk | the onboard ISP12160 on head F device 1, read by the stage and by `ql12160.sys` (INTA of device 1 is head F pin 1, which QEMU's `fuel` wires); an ISP1040 card in head E needs interrupts the model does not wire there (section 10) | the real Fuel's SCSI channel assignment and the public microcode on silicon are unknown |
| Keyboard | `ioc3kbd` finds the Fuel's own IOC3 on bus 1 and drives its PS/2 port; `usbohci` is the alternative | the stock PROM's diagnostic finds a keyboard on port 0 and a mouse on port 1 of the model's IOC3; the NT drivers were not reached |
| Display | VGA fixture in head E device 2 for a proof, with `-vga none` (without it the model fits its default VPro and the PROM's console moves there) | VPro (section 6) |
| Network | `ioc3net` exists, not run on an XBridge head F | optional, after the desktop |

## 4. Origin 350, Tezro and Onyx 350 (the PIC machines)

### 4.1 Facts

(E established, O observed, S software expectation, I inferred, A approximation, U unknown.)

| Item | Origin 350 | Tezro | Onyx 350 | Source |
|---|---|---|---|---|
| Node boards | IP53 two- or four-processor (`030-1868`, `1869`, `1959`, `2029`), or IP59 (`030-1989`): E | the same part numbers, so the same boards: E | the same; a captured module is a `030-2013` D board | public `hinv` inventories, Launcher datasheets `ip53-processor-assemblies`, `ip59` |
| Processors | R16000 rev 2.1 to 3.0, 600 MHz to 1 GHz, 4 to 16 MB secondary cache: E | same | same | same |
| Processor count | 2 or 4: E | 1 (one-processor interface board): E for the board, U for its CPU part; 2 or 4: E | 2 or 4: E | Tezro guides 007-4564-001, 007-4643-003 |
| PICs | one at widget 15: O (one published log) | 1 CPU: one at 15, I. 2 or 4 CPUs: widgets 11 and 15, E | one at 15 under the IO9: O | chips `tezro-widgets.md`; Launcher datasheet `onyx350-observed-host-compatibility` |
| Bedrock's widget | U | `0xa`: O | `0xb` on the captured module: O | Graphica PROM captures |
| IO9 on head 0 | IOC4 device 1, ISP12160 device 3, BCM5701 device 4: E | same | same | chips `pic-option-connector-map.md` |
| Head 0 device 2 | free option slot: I (two captures show a card there) | a TI PCI-to-PCI bridge `104c:ac28`, nothing known behind it: E for presence, U for contents | free: I | chips `tezro-widgets.md` |
| Keyboard and mouse | not established for this machine: U | tower: two PS/2 ports on the I/O daughtercard that extends the IO9; rack: first enclosure's serial daughtercard: E | the guide lists a four-port USB PCI card in the base module and two PS/2 connectors on the serial daughtercard: E | Tezro guides p. 32 and pp. 24 to 25; Onyx 350 guide 007-4632-001 pp. 47, 50, 53 |
| USB | an OHCI card at head 0 device 2 in one capture: O | rack capture: two OHCI and one EHCI function in a slot: O | the USB card above | Launcher research `chimera-graphics-attachment-20261024` |
| Graphics | V12 slot on the riser, widget 12: I (one capture) | tower V12 at widget 12: O; rack V10, widget U | InfiniteReality4 at widget 10 or V12 at 12 under the IX-brick: O, one capture each | same |
| Console | the L1's DB-9 is separate from the IOC4's serial ports: E | tower serial ports on the daughtercard | same as Origin 350 | Origin 350 and Tezro guides |

### 4.2 Gaps

| Area | Covered | Missing |
|---|---|---|
| PIC and IOC4 | the design of [stage 3](ip35-nt-platform.md#4-9-deltas-for-the-pic-machines) and rule R; the `pic` crate with its four device windows, the `ioc4` crate's byte lane and UART 0 console, and the HAL's head checks and pin routing over `pic` (host tests only) | the IOC4's interrupt mask and UART divisor, QEMU's P5, P7 and P11 (the HAL, the windows, configuration cycles, the stage's front-end and the IOC4's calendar clock have run on the model, sections 12 to 14) |
| Little-endian PIC | rule R, an approximation | a specification or a read on silicon (section 8) |
| Disk | stock `ql10wnt` with an ISP1040 card in a head 1 slot | the model has not launched a card there (P5); the onboard ISP12160 runs under `ql12160.sys` (section 13) |
| Keyboard | `ioc4kbd.sys` over the `ps2port` core: runs on the model (section 14) | which IOC4 port reaches which connector is unknown; `usbohci` serves the USB cards |
| Network | `bcm570x.sys` (BCM5701), an NDIS 3.0 miniport, built | `origin350-net` fails (section 4.4) |
| CPUs | two (Origin 300) | four; the first runs park the others by Bedrock CPU number |
| Second PIC | the stage takes a PIC at widget 11 when it answers and publishes it in platform block version 6; the HAL maps its heads as PCI buses 2 and 3, with pins at levels 32 to 47 and the four processors' own masks; the one-processor Tezro, which has one PIC, runs on the Origin 350's code (section 15) | `tezro-two-pic-desktop` has not been run, so none of this has met the model; no card sits behind widget 11 on the model |
| Display | none | headless on the first runs; a VGA card in a head 1 window on the model; VPro or InfiniteReality later |

### 4.3 What the chain loader changes

The design's [memory bring-up reduction](ip35-nt-platform.md#6-4-the-nt-arc-stage-on-the-pic-machines) (risk 15, "unknown whether silicon needs more") exists because no PROM has run before the stage. Under the chain loader the stock PROM has already brought memory up, and the stub puts back the word it programmed. That removes the risk for the chain-loaded route and leaves it only for the reset-vector proving path, which stays only as the bring-up tool ([D-0031](../decisions/D-0031-two-firmwares-alpha-style.md), amendment of 2026-11-27). What the PROM left in the PIC is big-endian state, and the stage reprograms the PIC anyway, so the PIC's little-endian mode remains the same approximation. The stage still has to take its RAM size from the saved record, cap what it describes at 512 MiB (KSEG0), and handle a PROM that swapped bank 0 with another bank (chips `memory-population.md`, KLCONFIG field `+58`), which the Origin 300 never hit.

### 4.4 The Onyx 350 beyond the Origin 350 (2026-11-29)

Written from records: nothing was built or run for this section, and nothing ran on hardware. It lists what an Onyx 350 needs that the Origin 350's code does not already do. Sections 4.1 to 4.3 and 11 to 16 are expected to hold for it otherwise (inferred: the same node family and IO9), but none of that has run on an Onyx 350 model. QEMU's `onyx350` is a test bench, never cited for what hardware does.

Read against shoji `main` `ed0b370b`. "Read" marks a statement taken from the commits and source named, not rerun. "Not run" means no boot or model run of it exists, here or in the notebooks. A repository fact carries no hardware rating; where a statement also says something about hardware, it keeps its rating.

**Which model.** QEMU's `onyx350` has no default topology and refuses a launch that names none. `onyx350-ip53` is the captured module's board (`030-2013-001` revision D, four 800 MHz R16000, 8 MiB caches, 8 GiB). `onyx350-ip59` is the 1 GHz twin; its manual page rates the reuse of the IP53's PIC and IO9 wiring on it an *approximation*, as no source describes either. Every proof here names the topology and uses `-ip53` first. The same page's launch table still marks `ip53` as the Onyx 350's default, against its own topology table and the datasheet's refusal; this design follows the refusal, and the table is a model-documentation fix made nowhere here.

What differs from the Origin 350, each with its rating (E established, O observed, S software expectation, I inferred, A approximation, U unknown):

| Item | Onyx 350 | Rating | Source |
|---|---|---|---|
| Bedrock's crossbar widget | `0xb` in a published PROM trace of a four-processor IP53 module; the Origin 350 and Tezro stage assumes `0xa` | O for the trace. That the module is an Onyx 350 is I: its graphics blade type and VPro sensor say so, and its owner calls the same system an Onyx4 node. Why it is `0xb` is U, so no rule may key on the product | Launcher datasheets `onyx350-observed-host-compatibility`, `ip53-processor-assemblies`; QEMU `ip53.rst`, Bedrock row and Onyx 350 section |
| DMA direct-map word | `0x00b0_0000`: widget in bits 23:20, offset 0, bit 17 clear. The Tezro's is `0x00a0_0000` | E for the layout and for what the PROM and IRIX write; I for the Onyx 350's value, which follows from the widget | [ip35-nt-platform section 4.6](ip35-nt-platform.md#4-6-dma) |
| Pin destination | each head's target widget (bits 51:48 of the word at `+0x38`) takes the same widget | S (IRIX writes it); whether the PIC implements `+0x38` or the Bridge-style pair is U | [ip35-nt-platform section 4.4](ip35-nt-platform.md#4-4-interrupts) |
| Processors and memory | four 800 MHz R16000 revision 3.0, 8 MiB, eight logical 1 GiB banks. A two-processor `030-1863-001` (600 MHz, 4 MiB) shows in an older Onyx 350 listing | O, one inventory each. Module `001c01` is not shown to be a base module or to boot alone | datasheets above |
| IO9 and network | `2U_INT_53` `030-1809-006` revision D at widget 15 with IO9 `030-1771-006` revision A, observed. The family's IOC4, ISP12160 and BCM5701 sit at devices 1, 3 and 4 of head 0 | O for the parts. The devices' numbers in this module are I: the capture lists the chips for the whole system and binds none to the module. So `ql12160.sys`, `ioc4kbd.sys`, `ioc4ser.sys` and `bcm570x.sys` serve it as they serve the Origin 350. Read: the `bcm570x` crate (`c392f67e`: 22 host tests against a software chip written from the same drivers, so a **software expectation**) and its NDIS driver (`e2da45ed`, which builds and links) exist, and `origin350-net` (`21229979`) is the ping check for them. `origin350-net` failed in three runs on main on 2026-11-29 and stopped at the stage on 2026-11-30 (notebook), so how the model's BCM5701 behaves under the driver is **unknown** | datasheet `onyx350-observed-host-compatibility`; [ip35-nt-platform section 3.3](ip35-nt-platform.md#3-3-the-pic-machines-pci-layout) |
| Keyboard and mouse | two PS/2 connectors on the factory serial daughtercard, and the USB card below | E that the guide shows both. Which IOC4 port reaches which connector is U, as on the Origin 350 | guide 007-4632-001 pp. 47, 50, 53 and the rear-panel figure on pp. 62 to 63 |
| Console | the L1's DB-9 is separate from the IOC4's four serial ports | E | the same guide |
| Factory disk | the guide gives the base module a factory SCSI disk; how it attaches is not stated | E for presence, U for attachment. The proofs boot from the model's IO9 disk as the Origin 350's do | the same guide; QEMU `ip53.rst`, missing devices |
| PROM | the capture reports 6.211; our payload is 6.210, which is instruction-identical to 6.211 in the routines compared | O. A run on 6.210 tests compatibility, not the captured machine's firmware | chips `prom-module-ids.md`; datasheet |
| Flash mode word | the model uses `0x549caf85` for 800 MHz and 8 MiB (the `shim status` line to expect); the `-ip59` board has its own word | A: a model derivation. No real Onyx 350 word is known | datasheet `ip53-processor-assemblies` |
| L1 class | the model answers type `0x38`, the class a graphics module's PROM reports | A: no L1 response byte was observed. What the stock PROM does differently in that class is U | datasheet `ip53-l1-identity-experiment` |

**Reading the Bedrock's widget.** Not implemented (read in `devarc/src/ip35.rs` and `devarc/src/ip53.rs`): the stage's `BEDROCK_WIDGET` is still the constant `0xa`, and the Origin 350 console line still says "(assumed)". Main has no code for it. The constant goes into the platform block and into the head's bring-up, which writes the direct map with it; the HAL then rewrites both heads' direct maps and routes the pins to the block's widget. On an Onyx 350 that aims DMA and interrupts at the wrong crossbar port. The stage must instead read it before it touches the head: take bits 23:20 of head 0's direct-map register (`+0x80`; the PROM stores its low word at `+0x84`), which the stock PROM wrote while initialising the head, and carry the value in the block's existing Bedrock word. The block's layout and the HAL are unchanged, since the HAL takes the widget from the block. If the value is below 8 or equals the PIC's own widget, the stage stops with a message that says so; it never falls back to `0xa`. The console line changes from "assumed" to the register it came from. This helps the Origin 350 and Tezro too, whose real widget is unknown (section 8).
Rating: the PROM's write and its field layout are **established**; reading it back after the PROM ran is a **software expectation**, and the value is the PROM's choice, not a reset value. Whether QEMU's PROM run leaves `0xb` there is **unknown**: the manual page sets the Bedrock's widget-control read-back to `0xb` and leaves the crossbar port at `0xa` (an approximation it names). If the model's PROM writes `0xa`, the model cannot show the Onyx 350's case. The first proof reports it. Recorded as a possible model gap and not changed here.

**The four-port USB card (usbohci under the HAL).** The guide puts it in the base module; its rear-panel figure shows it in "PCI 4, bus 2, slot 2" (the Onyx4 guide 007-4634-002 p. 70 shows the same place), **established** as a figure. Mapping guide bus 2 to PIC head 1 and the slot number to configuration device 2 is **inferred**: it is how the other guides' slots map. Public captures differ: an Onyx 350 listing shows four OHCI controllers, NEC `1033:0035` twice and `1033:00e0` at "PCI slot 2" (O, with the slot labels not reconciled to the guide's), and two Origin 350 PROM captures show a two-function OHCI card at head 0 device 2 (O). So the card's head and device are **unknown**, head 1 device 2 the likeliest. `usbohci.sys` already finds an OHCI controller by class on bus 0 or 1, so either head is reachable. What it lacks:

- The stage has not given any PIC head-1 card a BAR or turned on its memory decode and bus mastering (QEMU's option-card gap, section 11, is also unverified). Read: the new PIC list (`9e6c68a3`) and bus numbering (`252d8b1c`) do not change this. They name a second PIC and keep the IOC4's device number off later heads, so a card there is never taken for the IOC4, but only host tests call them; the stage and the HAL do not yet. The Onyx 350 has one PIC at widget 15 (**observed**, one capture), so the second PIC is not needed here, and a version 5 platform block decodes as one PIC.
- The driver scans configuration devices 0 to 7 at function 0 only and binds the first controller. A multi-function card has an OHCI per function pair; the keyboard may be on a port the driver never reads. It must bind every OHCI function (slot number = device | function << 5), and which port holds the keyboard is **unknown**.
- A NEC part's EHCI function owns the ports whenever the firmware set its configure flag, so the OHCI sees nothing. The routing rule is **established** by the EHCI specification; whether the stock PROM sets the flag is **unknown**, so `usbohci.sys` clears it when it is set.
- DMA from head 1 needs the 32-bit direct window, which a PCI-X head refuses ([ip35-nt-platform section 3.3](ip35-nt-platform.md#3-3-the-pic-machines-pci-layout)). A head holding only conventional PCI cards runs conventional PCI (**inferred**); the mode is readable (widget status bit 33) and a PCI-X result stops the driver with a message.
- The controller's interrupt is not routed; the driver polls, as it does on the Origin 300.

The model has no USB card (its page lists it as missing), so the driver can only be proved on a bench fixture, which says nothing about this card.

**Graphics is outside this round.** The captures show an InfiniteReality4 pipe at widget 10 or a V12 at widget 12, each in one posting of module `001c01`, under the IX-brick (O, one capture each). The route from the XIO connector to the Bedrock is **unknown**, and section 6's three unknowns about a graphics board's state and a little-endian host's byte order apply. There is no NT path for InfiniteReality4 and none is researched. The stage reads the identity word of widgets it probes and takes only PICs, so a graphics widget does not disturb it. The Onyx 350 desktop uses the bench VGA fixture of section 13, with no V12 fitted.

**Onyx4.** The host is an Onyx 350 module of the IP59 board (QEMU builds only that), a G2 or G2N brick with ATI cards carrying the graphics, which has no NT path (Launcher record alone, section 9). The Onyx4 guide assigns the keyboard and mouse to USB ports on the host, so there the USB driver is the only input route, and its Bedrock widget is read the same way. The Onyx4 host's widget is **unknown**; the model reports `0xa` as an approximation.

**Multiprocessor.** As on the Origin 350, and the code for four processors now exists. Read: the stage counts the processors from the four CPU-present registers (up to the four restart blocks `arcfw` holds), describes that many nodes, and a parked processor takes the block of its rank among the fitted positions (`9a271747`); the HAL keeps per-processor state for four and starts them in turn (`6c7e20b0`). This closes the earlier need to take the count from the presence registers, which also covers the two-processor `030-1863-001` board. Device interrupts stay on processor 0. Not run: neither commit has had a four-processor boot to the desktop. `origin350-mp-prom-desktop` (`5a86e2e0`, NT's multiprocessor kernel on four processors) fails: its 2026-11-29 run ended in a devarc panic, and on 2026-11-30 parked processors were found trapping on a Status write without KX and overwriting the stage's tree (fixed in the stage), after which the stage finds no disk on the bench QEMU (section 17). That it carries over to an Onyx 350 is **inferred** (same node family). What restart blocks the stock PROM leaves for the other processors is **unknown** (P16). Memory is 8 GiB: the stage still describes at most 512 MiB (KSEG0) from bank 0, and the 32-bit direct window still serves the first 2 GiB, so nothing here grows with the memory.

**Model gaps.** The open QEMU gaps of the PIC machines are P12 to P17 in [ip35-nt-platform section 7.1](ip35-nt-platform.md#7-1-what-the-pic-model-must-show). Those that bear on the Onyx 350 are P14 (bus names), P16 (restart blocks) and P17 (COM1's trace); P12, P13 and P15 concern the Tezro's bridge and second PIC.

Read for this section: Launcher `c5958ea2bb4` datasheets `onyx350-observed-host-compatibility`, `ip53-processor-assemblies`, `ip53-l1-identity-experiment` and the research note `chimera-graphics-attachment-20261024`; QEMU `sgi-origami` `dc8f89ebf33` `ip53.rst`; and this repository at `0cd585ef`. Guide pages are taken from those records; I did not reopen the PDF. No IRIX source, leaked Windows source or Windows Research Kernel was opened.

## 5. Firmware route per machine

| Machine | PROM | Mode source | Notes |
|---|---|---|---|
| Fuel | the family's CPU PROM; real Fuels ran 6.201 and 6.211, and 6.210 and 6.211 are instruction-identical in the routines compared (chips `prom-module-ids.md`): observed | the flash word at `+0x64`; `setmodebits` refuses the Fuel, which does not matter because the shim has its own flash routine. A strap from the PIMM's code nibble is not excluded: inferred | `shim status`, install and commit run on the model (section 10); the part's identify and the reset window are unknown |
| Origin 350, Tezro, Onyx 350 | the same image: a Tezro capture shows 6.210, and QEMU's `origin350` and rack Tezro profiles run it | the same word; `setmodebits` refuses the local node, so a one-node machine needs the shim's own flash routine | on the model the PROM reinitialised an invalid inventory and kept a CPU EEPROM and PSC mismatch (observed on the model); the stub overwrites the same 6.210 vector-table slots |

Whether the Bedrock replays the flash word at a cold reset is **inferred** for every machine here ([chain-load risk 1](chain-load.md#7-risks-and-unknowns)). The Fuel's code nibble from the PIMM makes the strap reading somewhat more likely there than on the Origin 300, and no source decides it. If it is a strap the stock PROM stops with progress code `0xb4` after `commit`, which is visible, and `restore` is the way back.

## 6. Graphics heads and the boot display

| Machine | Head and widget | Source |
|---|---|---|
| Fuel | VPro at 13 | odsy `widget-placement.md`, 31 captures: established |
| Tezro tower | VPro V12 at 12; video board at 13 | two inventories: observed |
| Origin 350 | V12 slot at 12: inferred; Onyx 350: InfiniteReality4 at 10 or V12 at 12 | one capture each: observed |

What the existing designs give: the shared `Head` trait, an ARC `DisplayController` node written by the stage, a VPro command-FIFO backend that never initialises the board and relies on the PROM's graphics console ([big-iron-graphics section 5](big-iron-graphics.md#5-vpro-odyssey)), a shadow-buffer miniport, and the finding that the host's physical address reaches a graphics widget unchanged. The stage finds the board by the part number `0xc013` in the widget's identity word (inferred); the node's identifier goes to the owner for naming ([D-0028](../decisions/D-0028-port-and-driver-names.md)). Each head costs a wired TLB page; widget 13's page pairs with widget 12 and would be a second wired entry beside the XBridge heads' pair (inferred, from the Origin 2000 design).

Three things are unknown, and each decides whether VPro works under the chain loader:

1. **Whether the board keeps the state the PROM's graphics console gave it across the shim's node reset.** The reset is the PROM's own restart stores to the Bedrock. Whether it resets the XIO widgets is unknown. A backend that checks and finds the board down gives up and leaves serial; the alternative is the full bring-up from power-on in odsy `software/kernel/bringup-without-prom.md`, which needs SGI's microcode from the user's media (microcode stays deferred, [D-0015](../decisions/D-0015-graphics-scope.md)).
2. **Byte order into a graphics widget from a little-endian CPU.** Bedrock and crossbar do no host byte reordering that is known, and a graphics widget has no bridge. The big-iron design lists it as an open gap ([section 6.8](big-iron-graphics.md#6-8-re-gaps)). The command FIFO takes 32-bit writes and the display FIFO 64-bit stores; which half a 32-bit store lands on for a little-endian host is unknown. Sources that would settle it: an odsy or kona page on a little-endian host, or a read on silicon.
3. **A serial-console boot** leaves VPro reset and quiet (inferred), so the first backend assumes `console=g`.

On the emulator none of these matter yet: QEMU's Fuel has a V12 slot for the VPro backend (its Tezro graphics options are unsupported), and the VGA fixture serves the first desktop proofs. That is not evidence for hardware.

## 7. Order and acceptance

| # | Step | Needs | Proof |
|---|---|---|---|
| 1 | `shim status` on `fuel`, `origin350`, `tezro-one-processor` | nothing | **done 2026-11-26** (section 10): the console shows the CFI identify, mode word and payload byte sum on each; notebook entry |
| 2 | Fuel desktop | **done 2026-11-26**: `Board::Fuel`, a devarc board row, `qlogic-isp`, `ql12160.sys`, the check file | `fuel-prom-desktop`: stock PROM, `install`, `commit`, then NT at a desktop with System Properties and winmsd naming the machine. Disk: the onboard ISP12160; display: VGA fixture; keyboard: the IOC3's PS/2 |
| 3 | Origin 350 banner | `pic`, `ioc4` crates, QEMU P1 to P5, P7, P11, four-CPU parking | the chain-loaded layer prints on IOC4 UART 0 with the PIC identity and head modes: **done on the model 2026-11-27** (section 12; QEMU an earlier change for P1 to P4; parking not done) |
| 4 | Origin 350 desktop (a display fixture; serial logon not done) | `ql12160.sys` behind the PIC, `ioc4kbd.sys`: **done on the model 2026-11-28** (section 14) | `origin350-prom-desktop`: logon and desktop on one processor, System Properties and winmsd naming the machine. Not done: four-CPU parking, the multiprocessor kernel |
| 5 | `tezro-one-processor`, then two-PIC Tezro | step 3's code; the second PIC's wired entry | `tezro-prom-desktop` for the one-processor board: **done on the model 2026-11-28** (section 15). Two-PIC Tezro: the stage, HAL and `tezro-two-pic-desktop` check have landed (notebook, 2026-11-29), not yet run on the model |
| 6 | Onyx 350 | step 4; the four-processor stage and HAL (read, host-tested, not booted); `origin350-mp-prom-desktop` and `origin350-net` pass on the Origin 350 first (both fail today, section 4.4); and the Bedrock's widget read from the PROM's programming (not implemented; the list below) | `shim status` on `onyx350,topology=onyx350-ip53`, then `onyx350-prom-desktop`, the Origin 350's four-processor desktop check on it |
| 7 | VPro backend on `fuel` | an IP35 HAL on the Fuel (step 2) and the three unknowns above | the VPro backend of [big-iron-graphics](big-iron-graphics.md) |

Step 6 in order (the delta is [section 4.4](#4-4-the-onyx-350-beyond-the-origin-350-2026-11-29)). Items 1 and 2 are host tests, 3 and 4 the proofs, the rest follow them:

1. **Read the widget** ([section 4.4](#4-4-the-onyx-350-beyond-the-origin-350-2026-11-29)). Host tests: a recording backend whose direct map the PROM left at `0x00b0_0000` gives widget `0xb` and leaves the register unchanged, and at `0x00a0_0000` gives `0xa`, so the Origin 350 and Tezro are untouched.
2. **HAL with widget `0xb`.** A host test over the PIC that checks both heads' direct maps become `0x00b0_0000` and a routed pin's destination names widget `0xb`.
3. **`shim status`, the smallest first proof.** It needs no change above: on `onyx350,topology=onyx350-ip53,nodes=1` with its own timekeeper stores (as in section 10) the PROM reaches its menu and the shim prints the CFI answer, the mode word (expected `0x549caf85`, a model derivation), little-endian state and a zero payload byte sum. This proves the PROM and the shim on the Onyx 350's board and nothing about its widget.
4. **Desktop, once the Origin 350's four-processor check has passed.** The stage and HAL for four processors are on main (`9a271747`, `6c7e20b0`), but `origin350-mp-prom-desktop` fails today, so this waits on it, and on `origin350-net`, which shares the arm and the IO9. `onyx350-prom-desktop` is one more case name in the arm of `tools/bootcheck/boot` that already serves `origin350-mp-prom-desktop` and `tezro-prom-desktop`, not a new launcher. It reuses that arm's install, commit and stage build, the IOC4 keyboard and COM1 drivers, NT's multiprocessor kernel (`KERNEL_MP=1`), the shim, PIC-head and processor-node markers, the NT banner `4 System Processors` and the proof stage. The four-processor check's proof-screen hashes are still to be recorded at its first passing run, so the Onyx 350's record the same way and cannot precede it. What changes: the machine line (`onyx350,topology=onyx350-ip53`, with the memory that topology takes) and the Bedrock marker, which should read `0xb` from the PROM. The proof then repeats section 14. A read of `0xa` on the model is a model gap to record (section 4.4), and the run then proves only the reading, not the Onyx 350's case. Run once.
5. **Network.** `bcm570x.sys` is the Origin 350's driver and `origin350-net` its ping check (built; fails today); nothing Onyx-specific is added, and an `onyx350-net` case follows the same arm once the Origin 350's passes.
6. **USB.** The stage assigns a head 1 card its BAR and enables it; `usbohci.sys` binds every OHCI function, clears an EHCI configure flag it finds set and refuses a PCI-X head. The proof needs a bench OHCI fixture on head 1 device 2 of `origin350` or `onyx350`; it shows the driver, not the card.
7. **`onyx350-ip59`.** Repeat item 4 once on the second board (an approximation, section 4.4).
8. **Onyx4 host.** Item 4 on QEMU's `onyx4`, with its keyboard on the USB driver.
9. **Graphics.** After the Origin 350's and Fuel's VPro work; InfiniteReality4 has no path.

The Origin 350 comes first among the PIC machines because it is the best evidenced and the one the owner has. The stage parks the model's spare processors as it did the Origin 300's.

## 8. Unknowns and what a physical Origin 350 could settle

Physical tests need the owner's explicit agreement to a proposal naming the unknown, the evidence tried, why that machine can answer, the smallest test, the safety precautions and the effort. None is proposed here. This table says only what such a test could settle.

| Unknown | What would settle it | Kind of access | Cost or hazard |
|---|---|---|---|
| The Bedrock replays the flash mode word at a cold reset, or the order is a strap (all IP35 and IP27 machines) | `commit` and a cold reset on a machine, then `restore` | flash write and erase of sector 0 | an interrupted erase leaves the node unbootable without an external programmer ([chain-load section 5](chain-load.md#5-safety-rules-for-writing-flash)) |
| The PIC's `sys_end` sense and Device bit 19 lane sense | one read of a PIC register, as chips records its one-read proposal | register read | needs a plan naming side effects and excluding read-to-clear registers |
| The Bedrock's widget on an Origin 350; widget 0's part; each head's bus mode and speed; slot device numbers | a verbose stock PROM capture and `hinv -v` with a card fitted | console output only | none beyond running the stock PROM |
| The Bedrock's widget on an Onyx 350 module, base or graphics, two or four processors, and why the one trace shows `0xb` | a verbose stock PROM capture and `hinv -v`; the owner has no Onyx 350 | console output only | none beyond running the stock PROM, on a machine we do not have |
| That the PROM's direct-map value is what a stage should read back | one read of head 0's direct-map register after the PROM has run, on the Origin 350 | register read | needs a plan naming side effects, as the `sys_end` row above |
| The USB card's head, device and PCI identity, which port holds the keyboard, and whether the PROM sets an EHCI configure flag | a PROM capture with the card fitted; an Origin 350 with a card in head 1 answers the driver's side but not the Onyx 350's wiring | console output; a card fitted | a card fitted to the owner's machine |
| The fitted boot flash part and whether the reset window reaches the tail | the shim's `status` (the CFI query is a command write to the part) | flash command | small; counts as a write |
| ISP12160 public microcode runs on the IO9's chip | an NT run | none | the NT disk, nothing on the board |

Not settled by an Origin 350 at all: VPro byte order and state (no VPro), the Fuel's mode source and flash part, the Tezro's second PIC, the Onyx 350's widget and USB card placement, InfiniteReality4 and the Onyx4's graphics.

## 9. Sources and exposure

Reverse-engineering repositories, read at the commits named: chips `f3955d44` (`platforms/ip35/{boot-flash,memory-population,tezro-widgets,pic-option-connector-map,xio-graphics-dma,reset-mode-bits}.md`, `platforms/ip34/system-timekeeper.md`, `platforms/bricks/graphics-topology.md`), odsy `e4a086c7` through the big-iron design.

Launcher `55195d023fa`, which keeps the public-capture and manual readings: datasheets `ip34-fuel`, `ip53-processor-assemblies`, `ip59`, `onyx350-observed-host-compatibility`; `machines/onyx4-g2.md`; `research/chimera-graphics-attachment-20261024.md`; `NOW.md` for which QEMU machines boot what. Manual page numbers (Fuel guide 007-4480-001, Tezro guides 007-4564-001 and 007-4643-003, Onyx 350 guide 007-4632-001, Origin 350 guide 007-4566-001, Onyx4 guides 007-4634-002 and 007-4297-001) are taken from those records. The PDFs were not reopened. The Library's page read failed on the Onyx4 guide, so the Onyx4 statement (an Onyx 350 module with a G2 brick, ATI cards, no NT path) rests on the Launcher record alone.

QEMU `sgi-origami` pull-request states were read from the forge: 2445 (`9da262fdc5c`), 2435 (`2b494d60f2a`) and 2431 (`017bd61a8a8`) have landed, 2442 is open. No IRIX source, leaked Windows source or Windows Research Kernel was opened. Sections 1 to 9 are design; sections 10 onward record runs. The RE pages and Launcher records include readings of shipped PROM and IRIX binaries, used here for behaviour only.

## 10. What ran on 2026-11-26

All of it on QEMU `sgi-origami` `b5d0e2ed2da` and SGI's PROM 6.210; nothing on hardware. Logs and the trace are in the [ip35 notebook](../notebooks/ip35.md#2026-11-26-fuel-and-the-other-ip35-machines).

**Step 1.** `shim status` on `fuel` (one R14000, 512 MiB), `origin350,topology=origin350-ip53` (four R16000, 2 GiB, the only size the topology takes) and `tezro,topology=tezro-one-processor` (one R16000, 4 GiB): the PROM reaches its menu on each, `boot -f dksc(0,2,8)shim status` reads the AMD CFI answer, the mode word (`0x549aa985` on the Fuel, `0x589bad85` on the other two), reports big-endian, no boot block and a payload byte sum of zero. **Observed on the model.**
The flash and its sector layout are the model's, so this does not settle the fitted part or the reset window (chain-load risks 6 and 12, still **unknown**).
On the two IO9 machines the PROM also found the shim disk behind the IO9's ISP12160. The IO9 machines need their Timekeeper stores, which `devarc/run-qemu.py` binds with `DEVARC_NVRAM`.

**Step 2.** On `fuel` the chain runs through install, commit, the little-endian stage (`board Fuel (IP34), CPU R14000, RAM 256 MiB`: the PROM's memory configuration is two 256 MiB banks, as on the Origin 300), the HAL and NT's kernel banner (`1 System Processor [256 MB Memory]`). The board row needed a name, board kind 5 and one HAL enum variant; the processor count and RAM came out right without code.
The first attempt booted from an ISP1040 in head E and stopped there: **QEMU's `fuel` connects no INTx for head E's slots**, so the card's interrupt never reached the Bedrock and NT's `ql10wnt` reset the SCSI bus in a loop. Rating: the missing wiring is **observed** on the model (trace and source); the real Fuel's slot wiring is **unknown** (the guide gives slots, buses and speeds, no INTx), so a map for the model would be an **approximation**, and a harness or HAL stand-in for it was rejected as a pass on a model gap.
It closed through the second route instead, the Fuel's real disk path: QEMU's `fuel` models the onboard ISP12160 at head F device 1 and wires its INTA to head F pin 1 (read in `baseio_build_fuel`; the manual page lists the chip on the Fuel; the model runs no RISC code and accepts the microcode download, which the page rates an approximation). The new `qlogic-isp` crate drives it for the stage (polled) and for `ql12160.sys` (interrupt-driven); the HAL now routes head F's pins on Hub levels 24 to 31 and gives bus 1 its own vector range. `fuel-prom-desktop` boots NT from that controller to a logged-in desktop, and System Properties and winmsd show `MIPS-R14000`, `SGI-IP35`, 256 MB and `OrigiNT HAL (IP35)` with one processor ([ip35 notebook](../notebooks/ip35.md#2026-11-26-fuel-desktop)).
What the desktop does not show: the Fuel's name. The identifier is the platform name, `SGI-IP35`, as on the Origin 300 (a board id after it is still a proposal in [ip35-nt-platform](ip35-nt-platform.md)); only the stage's console line says "Fuel (IP34)". Not run: the USB keyboard on the Fuel's OHCI, VPro, the real board.

## 11. What was built on 2026-11-27

The crate `crates/pic` (README there): the register map, the identity check (parts `0xd102` and `0xd112`, revisions 1 to 3), the head bring-up of section 4.9 for a little-endian CPU, configuration cycles with sub-word edits by read-modify-write, the pin routing (INTA and INTC to pin *d* - 1, INTB and INTD to that xor 4; Bedrock level 16 + 8 per head + pin; destination word with the vector in 55:48 and the address in 47:0), the end-of-dispatch force and the 32-bit direct window, which a PCI-X head refuses. Twenty-one host tests drive a chip written from the register description: 64-bit registers that a little-endian CPU sees byte-reversed while Control bit 9 is set. `tools/build check` runs them. **Observed on the host tests only** at that date; sections 12 to 14 ran it on the model.

Two choices differ from the design's text. The head is found in either byte order, since the chip leaves reset big-endian and the stage clears bit 9 itself (the same hand-off as the XBridge's). And the Control read-back checks only the widget number and bit 9: QEMU's PIC keeps only bits 27:24, 15:12, 9 and 3:0 (`pic_widget_control_mask`), so a full compare would fail there for bits 31:29, 21 and the bus number in 55:48, which no code here reads. Interrupt mode is all ones (a clear packet on a pin's falling edge, as OpenBSD sets it), so the Bedrock's level drops with the pin as it does on the XBridge; IRIX writes 0 at attach and sets bits per pin on connect.

**QEMU gaps found** (read from `hw/pci-host/sgi-pic.c` and `pic.rst` at `b5d0e2ed2da`): the model's PIC gaps are tracked as P1 to P17 in [ip35-nt-platform section 7.1](ip35-nt-platform.md#7-1-what-the-pic-model-must-show). P1 to P4 (little-endian lanes, the IOC4's byte lane) were supplied by QEMU an earlier change (section 12). The table of that date is `git show 9299e33b:docs/designs/ip35-family.md`.

### 11.1 The HAL over the crate (later on 2026-11-27)

The platform block has a second layout, version 5 with board kind 6 (`Board::Origin350`): the PIC's widget, the Bedrock's widget, the node, the processor count, the IOC4's pin and device, and the occupied-device masks of head 0 and head 1 (configuration devices 1 to 4). Head 0 is NT's bus 0 and head 1 bus 1, so the HAL's `bridge_widget` and `io_widget` both name the PIC widget. A Tezro's second PIC is in version 6 of the block (section 4.2). The XBridge boards' version 4 block is unchanged, so no stage or boot check moves.

On such a board phase 0 checks both heads with `Head::check` (identity, little-endian mode, swappers off, direct map naming the Bedrock; a head still big-endian or not a PIC is a HAL bug check with its own reason), masks and clears the Hub's levels and routes the pins on the same levels the XBridge heads use (head 0 on 16 to 23, head 1 on 24 to 31). Section 11.3 says what it does after that. The end-of-dispatch force is not called: the pins are in clear-packet mode, so the Hub bit stays set until the pin falls and a re-read of the pending bank finds a still-active pin.

**Observed on the host tests only** (`ip35` 79 tests, `pic` 23): the HAL against a recording double and the register-description chip, at that date.

### 11.2 Device windows and the IOC4 console crate (later on 2026-11-27)

`pic::window` holds a head's four device windows: two of 2 MiB and two of 1 MiB at `+0x20_0000`, `+0x40_0000`, `+0x60_0000` and `+0x70_0000`, each aimed at a PCI megabyte and at memory or I/O space by Device(n) bits 11:0 and 12. The layout is the XBridge's with four windows; it is a **software expectation** (IRIX, OpenBSD and Linux headers). The reset values of Device(n) are unknown, so the table starts with every window free and writes the base and space bits while keeping the others; the 1 MiB windows are used first, and a 2 MiB window's base is rounded to an even megabyte (an **approximation** from the XBridge's reset bases; no PIC source states it). The PROM's own use of the base field, a window index and the widget number, differs and is not copied.

`crates/ioc4` holds UART *n* at `BAR0 + 0x380 + 8n`, the byte lane `BYTE_LANE` (a byte register at its address xor 3: layouts **established**, the rule **inferred**, the design's `Ioc4ByteLane`) and the polled UART 0 console, which keeps the firmware's divisor. Its clock and divisor, the keyboard, ring DMA and the byte-bus clock are not written. QEMU's IOC4 kept the plain offset (P3) at that date; section 12 has it at xor 3.

**Observed on the host tests only** (`pic` 27, `ioc4` 7).

### 11.3 One PCI layer for both bridges (2026-11-27)

`bridge::pci` now serves a PIC head as well as an XBridge, so the HAL no longer stops where the bus layer would start (the bug check `WHY_PIC_NO_BUS_LAYER` is gone). `Slots` gained `head: Option<u8>`: `None` is an XBridge, `Some(n)` is head *n* of the PIC at `widget`, and configuration dwords go through `pic::Head` for it. `Windows` is an enum over the XBridge's eight windows and `pic::window`'s four. A PIC head differs from an XBridge in five places and the layer takes each from the PIC crate: configuration devices 1 to 4 and 64-bit Device(n) registers; no reset claim on a window (all four start free); `pic::irq::pin_of` for the card's pin, so all four INTx lines reach a pin and the IOC4 has no pin special case; no big window (`plan_big` returns none: the alias-and-big-window route is not written); and head 1 in the same 16 MiB page as head 0, so the wired pair has one page and bus 1's pointers use the first. Every other port builds against the same layer with `head: None`.

On a PIC board phase 0 now takes the IOC4's BAR0 from configuration device `ioc3_device` of head 0 (where the firmware stage put it), maps UART 0 through a window of head 0 and prints the banner there ("PIC" in place of "XBridge"), through `console::Uart`, which tags the address with the chip so the XBridge boards keep the IOC3's registers. The direct map for DMA is read from head 0. The Origin 300's and Fuel's code paths are the XBridge's, unchanged.

Not done at that date: the IOC4's own interrupt mask is not cleared at phase 0; the UART clock and divisor stay the firmware's; a head in PCI-X mode, which has no 32-bit direct window, is not refused for DMA; `HalAssignSlotResources` serves bus 0 only, so a card on head 1 is not assigned.

## 12. The stage's Origin 350 front-end on the model (2026-11-27)

`ntarc` with features `ip35,chain,pic` (`devarc/src/ip53.rs`) is the layer the shim stages on the Origin 350. It maps widget 15's page, runs `Head::bring_up` on both heads (the PROM's big-endian state is found and left little-endian), writes the IOC4's BAR0 and command word through configuration cycles and a device window, sets the divisor from the head's bus-speed code and prints on UART 0. It then reads configuration devices 1 to 4 of both heads under the bus-error guard, starts an ISP12160 found on head 0 with the Fuel's polled driver, builds the tree with a 64-byte version 5 platform block (board kind 6; the masks are the occupied devices) and stops at `nothing to boot`. The check is `origin350-prom-stage`; the run is in the [ip35 notebook](../notebooks/ip35.md#2026-11-27-the-stages-origin-350-front-end-runs-on-the-model).

QEMU `sgi-origami-pic-le` `e5558ae9d39` (an earlier change, cleared by independent review, in the merge queue) supplies P1 to P4: Control bit 9 and the lanes follow rule R, and the IOC4 sits at address xor 3. Without it `bring_up` fails its read-back, as section 11 said. **Observed on the model.** The model and the crate share rule R, so a pass says they agree and nothing about a PIC.

Still unknown or not done: the Bedrock's widget on this board (0xa is assumed), whether the stage's UART divisor suits a real IOC4, the stage's use of PCI-X heads, a head 1 option card (P5) and the stage's 256 MiB cap, which hides what the PROM's record says.

## 13. NT on the Origin 350's PIC, to the logon screen (2026-11-27)

`origin350-prom-boot` takes the section 12 run on: a Jazz-made NT disk at id 1 of the IO9's ISP12160, the stage reading it with the polled driver and handing over to `osloader`, NT's uniprocessor kernel starting our HAL, `ql12160.sys` reading the system, and `originfb.sys` driving QEMU's VGA card. The HAL's first run on a PIC board prints `OrigiNT HAL (IP35): Bedrock 0x2c11006c, PIC 0x3d102049 at widget 15` on the IOC4's UART 0 (so phase 0's head checks, pin routing, windows and console all took the version 5 branch), the kernel shows `1 System Processor`, and Win32 reaches the Begin Logon screen at 800 x 600 x 16 with the Service Control Manager's box, the same screen as `origin300-logon`. **Observed on the model**, with the caveat of section 12: the model and the HAL share rule R.

Two changes made it run. `ql12160.sys` looked for the chip on bus 1 only; behind a PIC the IO9 is head 0, bus 0 ([ip35-nt-platform](ip35-nt-platform.md) says so), so it now scans bus 1 and then bus 0, and INTA of device *d* is pin *d* - 1 there, so the level it names is *d* where an XBridge head's is *d* + 1. And the check puts QEMU's VGA card in head 0's free device 2, a bench display (the card is not part of the product; device 2 is where the IO9's second connector is, inferred), taken up by `originfb.sys` with no change. Disk reads and the card's window both worked, so the Bedrock level a PIC pin raises reached the CPU on the model and head 0's four windows (the IOC4, the ISP12160, the card's frame buffer and registers) were enough.

Seen by reading and not yet hit: `Platform::io_slots` (head 1) takes the IOC4's pin and device from the block, but the IOC4 is on head 0 here, so a head 1 card with the IOC4's device number would be treated as it.

## 14. The Origin 350's desktop on the model (2026-11-28)

`origin350-prom-desktop` takes section 13's boot on to a logged-in desktop: Ctrl+Alt+Delete and Return typed on QEMU's IOC4 PS/2 keyboard reach NT through `ioc4kbd.sys`, then System Properties and Windows NT Diagnostics open and name the machine (`MIPS-R14000`, `SGI-IP35`, 262,144 KB RAM; the HAL is `OrigiNT HAL (IP35)`). **Observed on the model**, with the caveat of section 12: the model, the stage, the HAL and the drivers share rule R.

`ioc4kbd.sys` is `ioc3kbd.sys` with the IOC4's chip code in the shared `ps2port` core: it finds the first `10a9:100a` on bus 0 or 1, maps BAR0 and uses the five 32-bit registers at `0x200` to `0x210` with the IOC3's layout (`ioc4::ps2`; layout **established** as the shipped kernel's code, bit names from OpenBSD's `iockbcreg.h`). The words keep their plain offsets and values on a little-endian CPU (the byte lane covers only the UART and byte-bus blocks). The driver polls, so the IOC4's interrupt word is untouched. Reset replies match the Fuel's IOC3 (`00aafa02` keyboard, `00aafa03` mouse); the model's port 0 is the keyboard, and which port reaches which connector on the real IO9 is **unknown**.

The first run reached the desktop and then showed an Invalid System Time box over it: the HAL's calendar clock read was IOC3-only, so on a PIC board `HalQueryRealTimeClock` answered false. The clock part now takes the console chip's BAR0 whichever chip it is, because the IOC4's byte bus puts the clock at the same offset and lane (`BAR0 + 0x87ff8`, byte registers at offset xor 3, year base 1968; section 4.10 of the platform design). The clock is read on the model through QEMU's DS1744 at that window. **Observed on the model** only: the part on a real IO9 is **unknown**, and the model and the HAL again share the lane rule. The check fixes the guest clock to mid-day as the Origin 300's does.

Two things seen and left: winmsd lists two processors (CPU 0 and 1) while the kernel is the uniprocessor one with `1 System Processor`, because the stage describes two NT processors on the Origin 350 as it does on the Origin 300; and the model's R16000 is still named `MIPS-R14000`.

## 15. The one-processor Tezro's desktop on the model (2026-11-28)

`tezro-prom-desktop` runs section 14's check on QEMU's `tezro,topology=tezro-one-processor` (one R16000, 4 GiB) with no change to the stage, the HAL or the drivers: the board has one PIC at widget 15 (**inferred**: no inventory shows it), the Bedrock's widget is the stage's assumed `0xa` (**observed** in the Graphica PROM captures), and head 0 carries the IO9's IOC4, ISP12160 and BCM5701 at devices 1, 3 and 4 as on the Origin 350. The stock PROM 6.210 reports `1 CPUs on 1 nodes found`, the stage prints `board IP53 (Origin 350, Tezro)` (it cannot tell the products apart and no longer says "Origin 350"), the kernel `1 System Processor`, and System Properties and winmsd show `MIPS-R14000`, `SGI-IP35`, 262,144 KB RAM, one processor listed (CPU 0) and `OrigiNT HAL (IP35)`. **Observed on the model**, with the caveat of section 12: the model, the stage, the HAL and the drivers share rule R.

What differs from a real Tezro and was left alone: QEMU does not model the TI `104c:ac28` PCI-to-PCI bridge that all five Tezro listings show at head 0 device 2 (its manual page lists it as missing), so the bench VGA card takes that device; the model names the PIC's head bus `pic-pic-xio-f-head-0` here and `pic-pic-head-0` on the Origin 350; the PROM's L1 dialogue steps PLLs for CPUs B to D on a one-processor board; the model still reports the R16000 as `MIPS-R14000`. The 4 GiB is a memory kit the model chose, and the stage addresses 256 MiB of it as on the Origin 350. Not done: the two- and four-processor board's second PIC at widget 11, the tower's PS/2 ports on the I/O daughtercard (the model's port assignment is the Origin 350's), `bcm570x.sys` and the multiprocessor kernel.

## 16. COM1 on the IOC4's UART 1 (2026-11-28)

`ioc4ser.sys` takes `serial.sys`'s place on the Origin 350 and the one-processor Tezro: UART 1 is COM1 and UART 0 stays the HAL's console. It is [`ioc3ser`](../../drivers/ioc3ser/README.md)'s polled driver on a shared core ([`serialport`](../../drivers/serialport/README.md)), with the IOC4's register functions in `ioc4::uart`: byte registers at the address xor 3 (rule R, **inferred**), IRIX's divisor `(clock + 8 baud) / (16 baud)` refused beyond 1 percent (**established** as IRIX behaviour), UART 1's transceiver pin set to RS-232 (**established** from SGI's Linux and IRIX). On load it loops the transmitter back and sends 256 bytes at 9600 and 115200 baud; both desktop checks wait for the four lines and still reach the desktop ([notebook](../notebooks/ip35.md#2026-11-28-com1-on-the-ioc4s-uart-1)).

The clock is the open point. IRIX and the PROM take it from the PIC's Control speed field (bits 5:4) and never read the IOC4's `+0x24`; the HAL does not hand that field to drivers, so the driver reads `+0x24` bit 0 as OpenBSD does. QEMU's model reports 33.33 MHz on the Origin 350 and 66.67 MHz on the Tezro, both approximations by its manual page, so the divisors written (217 and 434 at 9600 baud) show the rule, not the hardware's clock. On silicon a wrong choice would halve or double every rate, so the platform block should carry the speed field and the driver should read it from there when the HAL's PIC work reaches it.

Not done: a pattern over COM1 with NT's `mode` and `copy` (the Origin 350 checks open no command window and the boot script wires no host socket to UART 1), UARTs 2 and 3, interrupts, hardware.

## 17. Does the PIC's 32-bit direct DMA follow control bit 9? (2026-11-30)

**Question.** A device's 32-bit direct DMA is a byte exchange or a byte stream depending on its Device register's `swap_direct` bit (bit 19) and the bridge Control register's `sys_end` bit (bit 9). QEMU `44c1ecee00d` made a clear bit 19 exchange each 32-bit word, which is the Bridge's sense with bit 9 set, and says in its page (`docs/system/mips/sgi/hardware/pic.rst`) that the model does not read bit 9 for DMA. Our little-endian stage and HAL clear both bits (rule R, [ip35-nt-platform section 2.3](ip35-nt-platform.md)), and the ISP12160's rings now arrive word-exchanged on the model ([notebook, 2026-11-30](../notebooks/ip35.md)).

**Answer.** No public document states the PIC's behaviour, so nothing about the PIC is established. The Bridge's behaviour is: bit 9 selects which of two lane tables applies, and bit 19 picks the table's swapped or unswapped column, so the two bits cancel. With bit 9 clear, bit 19 clear is a plain byte stream. The software that ran on little-endian hardware behind a PIC (SGI's Linux on Itanium) never sets bit 19 for an ordinary card and never writes bit 9, and it works only if the PIC does the same as the Bridge. Our stage is right to leave both clear. The model is the part to change: it should invert its 32-bit sense when control bit 9 is clear.

**What the Bridge specification says.** Appendix A (revision 4.0, printed pp. 131 to 146) has two sets of tables, "A.1 Big Endian System" (Tables 65 to 80) and "A.2 Little Endian System" (Tables 81 to 96), each with a "with Byte Swap" and a "No Swap" column of transfers. The tables run from the system bus to PCI only. In the little-endian set, "No Swap" carries a word with its bytes in the same lane (Table 91, p. 145: the byte at address 0 stays on PCI lane 7:0), and "with Byte Swap" reverses the four bytes (Table 83, p. 141; Table 81, p. 140). In the big-endian set it is the other way round: "with Byte Swap" keeps each byte's address (Table 65, p. 132) and "No Swap" reverses (Table 73, p. 136). The Control register's field is "System Endianess 1 = Big, 0 = Little" (Table 11, printed p. 22), and the Device register's bit 19 is "Enable Swapping in Direct Map Mode 1 => enabled. When enabled the byte swapper exchanges data per Appendix A" (Table 36, printed p. 42). The specification never says in one sentence that bit 9 picks the table; that link is the reading of the section headings against the register name. It also has no PCI-to-memory table, so using the same permutation for DMA is an inference (the swapper is a lane permutation and its own inverse), supported by Linux and OpenBSD, which compensate for the same permutation in software when it is off. I read these pages from the Library's OCR text, which garbles the table cells; the byte letters are legible enough to see the lane order, and the Library's own transcription of Tables 11 and 36 matches.

**Table: does a 32-bit word of direct DMA come out byte-exchanged?**

| Chip | Control bit 9 | Device bit 19 | Exchanged? | Rating | Source |
|---|---|---|---|---|---|
| Bridge | 1 (big) | 1 | no, byte stream | **established** for the processor-to-PCI direction; the DMA direction **inferred** | Bridge spec rev 4.0, Table 65, Table 36 |
| Bridge | 1 | 0 | yes | same | Table 73 |
| Bridge | 0 (little) | 0 | no, byte stream | same | Table 91 |
| Bridge | 0 | 1 | yes | same | Tables 81, 83 |
| XBridge | 1 | 1 | no | **inferred** (the XBridge's Device register block is "identical to Bridge revision 4.0" in the Library's transcription; I did not read its Appendix A) | XBridge spec rev 0.5 Table 37 (register map) and the `sys_end` row (Table 42, as cited in section 2.3, not rechecked); OpenBSD `sys/arch/sgi/xbow/xbridge.c` ~2457-2467 sets bit 19 for ordinary cards on a big-endian host |
| XBridge | 1 | 0 | yes | **inferred** | same |
| XBridge | 0 | 0 | no | **inferred** | by the Bridge's rule |
| XBridge | 0 | 1 | yes | **inferred** | by the Bridge's rule |
| PIC | 1 | 1 | no | **software expectation**: Linux 2.4 `pcibr_dvr.c` sets bit 19 for a byte-stream request and clears it for word values through one path for XBridge and PIC (`IS_XBRIDGE_OR_PIC_SOFT`), with the flags' meaning in `pciio.h` | IRIX and OpenBSD set it for ordinary cards on a big-endian host (see the design's section 2.3 table) |
| PIC | 1 | 0 | yes | **inferred** | same drivers |
| PIC | 0 | 0 | no | **software expectation** that it is a byte stream, **inferred** from the Bridge for why: SGI's Linux on Itanium (PROM clears bit 9) never sets bit 19 for an ordinary card, so a PIC that ignored bit 9 and exchanged on bit 19 clear would hand every little-endian driver word-reversed rings | `arch/ia64/sn/io/snia_if.c` (`snia_pciio_dmatrans_addr` and `dmamap_alloc` strip `PCIIO_BYTE_STREAM`); `sn2/pcibr/pcibr_dvr.c` (swap set only on that flag); mainline `arch/ia64/sn/pci/pcibr/pcibr_dma.c` `pcibr_dmatrans_direct32` (no swap written at all) |
| PIC | 0 | 1 | yes | **inferred**; the only driver that asks for it behind a PIC is the IOC4's, which numbers its bytes big-endian across the lanes (`sn2/ioc4/sio_ioc4.c`, which requests a byte stream on its 64-bit window) | design section 2.3 |

The PIC cells are one rule, not four independent facts: "the PIC matches the Bridge". Nothing observed on a PIC separates it from "the PIC always uses the bit-9-set sense", because no source here shows a little-endian host leaving bit 19 clear on a PIC and reading a word-structured ring back. Itanium Linux is the nearest thing: it did run word-structured drivers behind PICs with both bits clear, and under the other reading those drivers would have needed an exchange that nothing in them provides. That is a software expectation about drivers I did not read device by device, not a measurement.

**What Linux sets for a little-endian host, and why.** Bit 9: nothing. No SN2 code writes `sys_end`; the SN2 PROM clears it (design section 2.3, from the PROM's code), and `pic.h` only names the field. Bit 19: clear for every ordinary card, because `snia_if.c` strips the byte-stream flag before the generic code sees it, so `pcibr_dvr.c` never sets `BRIDGE_DEV_SWAP_DIR`; the comment there says a PIC "must not" get the flag. The reason is the table above: with a little-endian system and a little-endian card the unswapped path is already the one that keeps words and bytes both. The IOC4 is the exception, because its register and ring bytes are numbered big-endian, so it is the one device that needs the lanes crossed.

**Recommendation for our little-endian MIPS firmware.** Keep Device bit 19 and Control bit 9 clear for the ISP12160, the BCM5701 and option cards, as rule R has it. Do not set bit 19 to make the model pass: if the PIC follows the Bridge, the stage would then exchange every ring on silicon. The defect is in QEMU's `pic_dma_exchanges` (the 32-bit window): it should read the Control register and invert its sense when bit 9 is clear, with a page row and a qtest that runs both bit-9 settings, an approximation until a PIC specification or a read on silicon settles it. Until then the stage cannot scan the ISP12160 on QEMU builds with `44c1ecee00d`. The IOC4's ring DMA is off in our drivers, so its exception does not bite yet. A discriminating read on silicon needs a card with a known-word-structured ring behind a PIC with bit 9 clear (section 8's `sys_end` and bit 19 row) and the owner's agreement to a proposal.

**Not covered.** The PIC's 64-bit direct window (address bit 55) and its interaction with bit 9; translated-window swapping; 64-bit data phases. Vendor source read for this section: none. The XBridge's Appendix A was not read.
