# Big-iron graphics: IMPACT, VPro and InfiniteReality under NT 4.0

Status: design, not implemented. Nothing here has run under NT. It covers the display drivers (a VideoPort miniport under
stock `framebuf.dll`) and the HAL boot-display backends for SGI's XIO workstation and big-iron graphics: IMPACT (the
MGRAS board family), VPro (Odyssey) and InfiniteReality (KONA). The [replan](../plans/replan.md) section 2.6 summarises it.
Names are placeholders until the owner names them.

The reverse-engineering requests of section 10 were answered on 2026-11-25 and are folded in below, replacing the claims they
corrected. All four sets of answers are reviewed (section 2 lists the revisions). The owner also added one requirement, STOP
screens on every head after logon (section 3.4).

## 1. Answer first

| | IMPACT (MGRAS) | VPro (Odyssey) | InfiniteReality (KONA) |
|---|---|---|---|
| Host interface | 64-bit register-addressed command FIFO in a 2 MiB XIO window; DMA by page list | 32-bit command FIFO and 64-bit display FIFO in an XIO window of about 4 MiB; DMA by 128-byte descriptors | 16 MiB XIO window: command FIFO page, host-interface registers, map RAM for DMA |
| Host-addressable frame buffer | no | no | no |
| Simplest NT path | shadow buffer, push dirty bands as rectangle fills; a plain-FIFO block write is the candidate after that | shadow buffer, push by PIO pixel chunks first, DMA after (a DMA write with no drawable binding is unproven) | shadow buffer, push with the X server's pixel tokens; DMA above 0x8000 or 0x9000 bytes |
| Who brings the board up | the PROM when the console is graphics. With `console=d` the shipped Origin PROM returns before it touches any board (observed), so a serial console leaves the board at power-on state; the Octane PROM leaves it initialised but blank (software expectation) | both PROMs, when the console is graphics (observed: the IP35 PROM carries the same driver); with a serial console the board is reset and not started (inferred) | the PROM's text console; the host loads all four firmware files for the desktop |
| Microcode we must load | none: the PROM loads none and draws text without any | none when a PROM started the board (it loads the built-in program, the same on both PROMs and the kernel) | none for text; the ARM firmware, slot table, distributor program and engine program for the desktop |
| First test bench | QEMU Origin 2000 with an SI at IO3: the SI Viz Console is a shipped Origin 2000 option, so a real configuration | QEMU Octane2 (emulator-only NT) or Fuel (after the IP35 HAL) | QEMU Onyx2 (the authentic host) |
| Biggest RE gap | whether a plain-FIFO write needs host-interface microcode; execute completion | the board's side of DMA; the hardware contract behind any of it | what each bit of the pixel-setup words means (reproduce, not derive) |

Recommendation, in order (section 9): IMPACT text then desktop on the Origin 2000 bench; the InfiniteReality text backend
on the Onyx2; VPro when an IP30 or IP35 HAL runs; InfiniteReality desktop and the IMPACT DMA push last. The first
milestone is the NT kernel banner and a STOP 0x7B screen drawn by the HAL on an IMPACT board, with a boot check
that hashes the screen (section 9.1). From the desktop milestone on, every head also passes the STOP-over-desktop check of
section 9.2.

The three families share one shape, because none has a frame buffer the CPU can address. Pixels reach the board
through command streams or DMA, so every desktop driver is a shadow buffer with a refresher, the Newport pattern
([windy 5.5](windy-nt-platform.md#55-display)). The boot-display backends are smaller still: filled rectangles, glyph
rows and a palette.

## 2. Rules and sources

Ruling 24 of the replan decides what a driver may be written from. In order: our reverse-engineering repositories, then other
operating systems' drivers (BSD-licensed code may be adapted with attribution), shipped binaries read for behaviour, vendor
datasheets, and PROM behaviour. QEMU, iris and the graphics-arch emulator engines are test benches. Nothing below takes a
register fact from them, and where this document names a QEMU device it is to say what can test the driver.

Ratings are the six of QEMU's SGI manual pages, as in the other designs: **established** (a published specification states
it), **observed** (a shipped binary, capture or run shows it), **software expectation** (a public driver or the shipped PROM
assumes it), **inferred**, **approximation** (a stated model choice) and **unknown**. The reverse-engineering repositories grade what
a shipped binary does as "established"; here that is **observed**, and what the hardware must do for that binary to work is a
**software expectation**. None of it is a hardware measurement.

| Tag | Source | First read | Answers folded in, reviewed |
|---|---|---|---|
| gr4 | `gr4`, branch `origami-re`, IMPACT | `390b3e0` | `5914884` (reviewed) |
| odsy | `odsy`, VPro | `aa560398` | `e4a086c7` (reviewed) |
| kona | `kona`, InfiniteReality | `653fd5be` | `4e14bb94` (reviewed) |
| chips | `chips`, widget identity, crossbar, PROM console, XIO graphics DMA | `2ff3c09d` | `e55f6f15` (reviewed) |
| OpenBSD | `openbsd/src` at `7011342f6a72`, the last commit before the `sgi` port was retired (`sys/arch/sgi/dev/impact.c` revision 1.12, `impactreg.h`, `impactvar.h`; `sys/arch/sgi/xbow/impact_xbow.c`, `odyssey.c`, `odysseyreg.h`) | as listed |

gr4's `devices/re4/2d-transactions.md` cites a later community revision of the same driver, which I did not fetch. Paths inside a tag are relative to that repository.

What I did not read: the restricted source tree, the Library, any leaked Windows source or the WRK. gr4 carries a
vendor-source submodule; I did not open it. No wording or table is copied from a repository page. The 2026-11-25 answers were
read from the four repositories' pages, not re-derived: I opened no binary, and where a page rests on a source tree rather than
a shipped image (gr4's PROM hand-off and image-write pages) the fact is a **software expectation**, not **observed**. The
[boot display design](hal-boot-display.md) (the backend trait) landed after this one was written; section 3.3 now maps onto
the trait's names. I ran no guest and no emulator for this document.

## 3. What every family needs

### 3.1 The driver shape

- **Miniport under stock `videoprt.sys` and `framebuf.dll`** (ruling 20). All three report a linear mode and a frame-buffer
  range the miniport owns, not device memory. NT 4.0 display drivers run in kernel mode, so the shadow is a system-space
  mapping; the user-mapping question of replan 3.6 does not arise (inferred from the RAD4 result there).
- **Shadow and refresher**, as Newport: the miniport allocates the shadow, keeps a pool copy, compares per band of 16 lines
  and pushes what changed ([windy 5.5](windy-nt-platform.md#55-display), software expectation for the pattern, observed on
  Newport only). Cost per full frame is **unknown** for all three and is measured at milestone 2.
- **Channel order.** The push path rebuilds pixels, so each board's component order costs nothing; the miniport reports the
  masks of the shadow it presents and converts on the way out.
- **No frame-buffer window.** The evidence per family is in sections 4 to 6. It is a negative, so each is **inferred**: every
  window the shipped software and OpenBSD map is accounted for and none is pixel memory.

### 3.2 Where the board sits

| Fact | Rating | Source |
|---|---|---|
| The three boards are XIO widgets, not PCI devices. Widget part numbers: IMPACT `0xc003`, VPro `0xc013`, InfiniteReality `0xc102` | observed (the node PROM's classifier gives board types `0x53`, `0x54`, `0x51` for them; the numbers match Linux's published headers) | kona `devices/xg/README.md` "Widget identity and board type"; chips `devices/crosstalk/README.md` |
| On IP27 the widget's small window is 16 MiB, which holds all three register windows (IMPACT 2 MiB, VPro 4 MiB, InfiniteReality 16 MiB) | inferred (window sizes below; IP27 widget windows from the replan) | replan 3.2; sections 4 to 6 |
| One more 16 MiB wired page per graphics widget; the odd half of the pair that already holds the Bridge window is free | inferred | replan 3.2 and 3.6 |
| Octane widgets: graphics at 9 to 12 | software expectation | [octane design](octane-nt-platform.md) section 5 |
| A VPro board sits at widget 11 on the Octane and Octane2 (40 published `hinv` captures; two Octane captures put a V6 at widget 9), 13 on the Fuel (31), 12 on the Tezro (12), Onyx 350 (5) and Origin 350 (1). No capture puts one elsewhere. QEMU's numbers agree, and are not the evidence | established (what the captures print) | odsy `devices/board/widget-placement.md` |
| A graphics widget's request for host memory carries the host's physical address unchanged, so the Hub, the crossbar and the XBridge translate nothing; none of the Bridge family's mapped, direct or 64-bit forms is involved | established (the IP35 kernel's Hub routines return the address unchanged; both IP27 and IP35 boards are handed the physical address); inferred that the crossbar only forwards | chips `platforms/ip35/xio-graphics-dma.md`; odsy `devices/dma/README.md`; kona `platforms/ir/non-irix-driver.md` |

The HAL's backend and the miniport reach the board through the same address-space-1 pointer the IP27 HAL already hands
out (replan 3.1), so no kernel patch is needed. Octane devices sit in KSEG1 and need no wired entry.

The ARC stage describes the board in a display node, as the Indy design does ([windy 5.6](windy-nt-platform.md#56-the-configuration-tree)):
widget number, part number, mode, shadow base and size. The stage finds the widget by reading the identity word of each widget
(offset `0x04`) and matching the part numbers above (inferred; the classifier is observed in the node PROM). The tree carries
no register facts.

### 3.3 What a HAL boot-display backend needs

The shipped MIPS HALs export four display calls: `HalDisplayString`, `HalQueryDisplayParameters`,
`HalSetDisplayParameters` and `HalAcquireDisplayOwnership` (observed, [hal-boot-display-shipped-hals](../research/hal-boot-display-shipped-hals.md)).
The shared layer that landed in `crates/hal-display` ([hal-boot-display](hal-boot-display.md)) splits the work: a `Console` owns
cells, cursor, scrolling and colours, and a small `Head` trait (`size`, `reset`, `fill`, `glyph`, `copy_up`) is what each board
writes. A backend therefore supplies the following, and the right-hand column says where each lands on the trait. The three
families differ in the items marked.

| # | Need | Where it lands |
|---|---|---|
| 1 | **Find the board** from the ARC display node. No probing of its own. | the stage's node with a new identifier and data block in the chip crate; the HAL matches the identifier |
| 2 | **Map the window** through the HAL's wired entry, before any driver loads. | the head is built over an `mmio::Io` at the widget's address |
| 3 | **Check, then draw, never initialise from cold.** One bounded read of the firmware's state, bounded in time, so a machine whose board is down still boots to the serial console. OpenBSD attaches only when the firmware reports the board alive (software expectation, `impact_xbow.c`, `odyssey.c`). Whether a PROM started the board depends on the console: both VPro PROMs and the IO6 PROM's graphics install start it for a graphics console; with `console=d` the shipped IO6 PROM returns before touching any board (observed, section 4.4), and the VPro PROMs only reset it (inferred, section 5.5). The backend then gives up and the machine stays on serial. A cold bring-up is a separate, larger piece: written out for VPro (section 5.5), outlined for IMPACT by source reading (section 4.4), not documented for InfiniteReality. | `reset` does the read and returns `Fault` if the board is down |
| 4 | **Text** as filled rectangles and glyph rows into the current pixel format. Scrolling repaints from the cell store: OpenBSD does so because framebuffer-to-framebuffer copies are not reliable on IMPACT (software expectation, `impact.c` header comment). | `fill`, `glyph`; `copy_up` returns `Ok(false)` |
| 5 | **No mode switch.** None of the boards has a text mode; the boot display is the pixel mode the firmware left. Before a video driver runs, ownership reduces to the two text colours. After one has run, the board's state is the driver's and the backend must change its drawing path (section 3.4). | `reset` loads the colours; the post-driver switch is one added default method (section 3.4) |
| 6 | **Callable at any IRQL**, in a bug check, with interrupts off: polled FIFO waits, no allocation, no pageable code, one spin lock for SMP. | polled waits inside the head; the HAL's one lock |
| 7 | **Position and mode report**: columns, rows and cursor in character cells, from the pixel mode and the 8x16 font the HAL carries. | `Console::size` and `cursor` |

Nothing in this table asks the shared layer to change except the post-driver switch of item 5, and that is a default method the
existing heads ignore.

### 3.4 STOP screens after logon

Owner requirement (2026-11-25): a STOP screen must appear after logon on every head, drawn the way the textport draws, by a
simple polled PIO path. There is no ARM restart on InfiniteReality, because our emulators do not model the KONA ARM. Without this,
a bug check after the desktop driver loads would draw into a board whose state the driver changed and show nothing.

**Mechanism.** `videoprt.sys` registers the miniport's `HwResetHw` through `HalAcquireDisplayOwnership`, and the HAL stores
it ([hal-boot-display](hal-boot-display.md#handing-the-display-over)). On a bug check the kernel calls `HalDisplayString`, and
the HAL calls that routine, then reclaims the console. The backend must also learn that a driver ran. The proposal is one new
default method on `Head`, called by the HAL after a reset callback and before `reclaim`; Newport, RAD4 and `Linear` keep the
no-op, and the name is open. The backend then draws in a **post-driver mode** that uses the same token or pixel-write path the
desktop driver uses, in place of the PROM's text path:

| Head | Before a driver runs | After the desktop driver ran | Why it must change |
|---|---|---|---|
| IMPACT | the six-write fill and the character-row stores, with window ID 0 switched to 24-bit RGB (section 4.4) | the programmed-I/O block write (fill-mode block type 3: pairs of staged and executing character stores, one 32-bit pixel per 64-bit FIFO write) or the burst write (type 5, two pixels per store), after the raster-engine set-up of section 4.2. While the miniport's push is still rectangle runs, the six-write fill after re-writing the visual state is the same path | the miniport's pushes leave transfer, mask and fill-mode state that the first path does not re-write (inferred); the set-up of section 4.2 writes all of it |
| VPro | the PROM's state plus OpenBSD's rewrites (section 5.4) | the PIO rectangle write of section 5.2, one rectangle per character cell and no wider than 16 pixels | it starts with its own state words, so it does not depend on what the driver left, except that microcode is loaded and the FIFO is configured |
| InfiniteReality | the textport's sub-commands (section 6.3) | the X server's image path: load-GC, pixel-setup, load-position, load-clip and pixel-write tokens (and the finish token the sequence ends with), one image write per cell | the textport does not survive the firmware load: its token is reached by the ARM's buffer-configuration handler afterwards (observed, kona `platforms/ir/non-irix-driver.md`), and restoring it would need an ARM restart |

Rules that follow, all design and unproven:

- **Polled, bounded, single writer.** The bug check has stopped the other processors and masked interrupts; each wait is bounded
  (InfiniteReality: the fill-level poll of section 6.5; VPro: status bit 17; IMPACT: the FIFO-empty and busy words).
- **A command half sent.** A bug check can land inside the desktop driver's own write. InfiniteReality tokens carry no length
  field, so the HAL's first token would be swallowed as payload. Each miniport keeps a word recording how many payload words
  it still owes the board, and its reset routine pads the open command with zeros before the HAL draws. VPro's class-1
  words carry an operand count and IMPACT's staged writes do nothing until the execute mark, so the hazard is mildest there.
  What a board does with padded or truncated commands is request 17.
- **Whose words.** The InfiniteReality load-GC and pixel-setup words (20 of them) cannot be derived: no source says what each bit
  means, only the words IRIX sends for a given visual (kona). They must be the words the miniport used for its own visual, so
  the miniport leaves them in a block the HAL's backend reads; the block's name and place are open.
- **Cost.** A STOP screen is a few thousand cells, so per-cell writes are acceptable; measure it with the check of section 9.2.

## 4. IMPACT (MGRAS)

### 4.1 Host interface

| Fact | Rating | Source |
|---|---|---|
| Register window: 2 MiB from widget offset 0. FIFO status at `0x020008` (low byte, zero means empty), host status at `0x020000`, the numeric command FIFO at `0x020400` written as aligned 64-bit words, FIFO threshold registers at `0x040000` to `0x040030` | software expectation | OpenBSD `impact_xbow.c`, `impactreg.h`; gr4 `devices/re4/2d-transactions.md` |
| A command word carries a nine-bit register selector in bits 48 to 40, a 32-bit value in the low half, and an execute mark; a write without the mark only stages | software expectation | OpenBSD `impact.c` (`impact_cmd_fifo_write`); gr4 `devices/re4/2d-transactions.md` |
| The Octane's board (HQ4) uses this layout; the pre-ImpactSR boards of the Indigo2 use a different offset set (the `0x070000` group) | software expectation | OpenBSD `impactreg.h`, `impact.c` (`has_hq4`) |
| A second, privileged command window sits at `0x120400`; a DMA source-mapping port at `0x130400` | observed (what the kernel writes) | gr4 `software/kernel/hq4-host-interface.md`, `software/opengl/gl-commands.md` |
| Display state sits behind the same window: the main-mode register of the pixel-routing chip at `0x071c00` + `0x200`, the video controller at `0x072000` | software expectation | OpenBSD `impactreg.h` |
| What OpenBSD writes after firmware: FIFO thresholds (command: high `0x47`, low `0x14`, delay `0x64`; data: `0x40`, `0x10`, `0`), cursor off in the video controller, colour and transfer masks, a pointer register, a config register, the window origin, the pixel-routing chip's select, index and main mode `0x7a4`. The PROM already leaves the thresholds, masks and draw-buffer pointer as OpenBSD writes them; section 4.4 lists what it does not | software expectation | OpenBSD `impact.c` (`impact_setup`); gr4 `devices/mgras/prom-handoff.md` |
| A filled rectangle is six staged writes: fill mode, a second fill mode, packed colour (red bits 7:0, green 15:8, blue 23:16), the two corners (inclusive, x in the high half), and the alias write `0x18` with the execute mark | software expectation | gr4 `devices/re4/2d-transactions.md`; OpenBSD `impact_rop` |
| A glyph row is the character-row registers written with the execute mark after the same corners; background is 4:8:4 in the driver | software expectation | gr4 `devices/re4/2d-transactions.md`; OpenBSD `impact_putchar` |
| 1280 x 1024 at 32 bits per pixel, hard-coded | software expectation | OpenBSD `impact.c` (`IMPACT_WIDTH`, `IMPACT_DEPTH`) |
| Completion of an execute is not signalled; a FIFO that reads empty is not a finished primitive | unknown | gr4 `devices/re4/2d-transactions.md` open questions |

### 4.2 Frame buffer and DMA

| Fact | Rating | Source |
|---|---|---|
| No host-addressable frame buffer: the register map above has no pixel aperture, OpenBSD's `mmap` entry returns failure, and its copies repaint through the FIFO because board-to-board copies are unreliable | inferred (negative) | OpenBSD `impact.c`, `impactreg.h` |
| Host to board pixels by DMA is written out for both hosts: raster-engine set-up first (the registers of the table below, including the scan-width and DMA-type control commands), then the host interface: a translation table with one entry per 4 KiB page, the three mode words and the DMA mode words, privileged flags cleared, the TLB valid mask zeroed and the "host interface updates the TLB" bit set, control commands in order (table base, page granularity, pool page count and limit), the page list and transfer shape, a data-cache flush, a second flush, then the kick through the DMA control word. Every control command is a 64-bit store to the privileged command window (table commands at `0x130400`), header word `0x00400000 \| (0x800 + register) << 8 \| length` in the high half | software expectation (the Octane diagnostic's order; the kernel objects of both hosts for the constants) | gr4 `software/kernel/hq4-image-write.md` |
| Entry width: 64 bits on IP27 (the whole page frame number, copied from the kernel's page walk), 32 bits on IP30 (a 22-bit frame number, with the bits above it in DMA mode B). The selector is most likely bit 22 of `0x040918`, clear for 64-bit entries; both builds' code agrees and no board was read | inferred | gr4 `software/kernel/hq4-host-interface.md`, `hq4-image-write.md` |
| Address form: on IP27 the system physical address itself with the node number inside it (shift 31 with 9 bits in N mode, shift 32 with 8 in M mode; which the shipped kernel uses is unchecked); on IP30 HEART adds `0x20000000` to a physical address below its alias size, so a K0 or K1 page frame number is already the crosstalk page number. No attribute bits ride in an entry; whether bits 20 and 21 of the mode and pool words carry coherence is unknown | software expectation (the kernels' address rules) | gr4 `software/kernel/hq4-image-write.md` |
| The PROM never runs the DMA initialisation, so the three mode words (`0x040918`, `0x040920`, `0x040928`) and the pool registers are unset when the driver starts. The kernel's init writes `0x00200000`, `0x80200000` plus the hub's widget number in bits 19:16, and 0 on IP27, and `0x00680000`, `0x80280000` and 0 on IP30; it writes the widget number alone in bits 19:16 to pool words `0x4b` to `0x4f` (`0x00080000` on IP30) and `0x00100000` plus the widget to `0x4a` once (`0x00180000` on IP30); its install routine writes `0x4b` plus the pool with `0x00100000` plus the widget (`0x00180000` on IP30) | observed (the shipped kernel objects, read as disassembly; what the bits mean is unknown) | gr4 `software/kernel/hq4-image-write.md`, `devices/mgras/prom-handoff.md` |
| Completion is polled; no interrupt is used. A DMA write sends a set-CD-flag command, polls the CD bit of the privileged flags, then polls the DMA busy word (`0x020200`, an inferred offset) for the raster-engine DMA-active bit (bit 11) to clear, then waits for the raster-idle status bit (bit 1). The programmed-I/O write instead polls the busy word until its five busy bits (host-interface sync, host interface, command FIFO, CD, raster interface) are clear, then status bit 1, and sends no CD-flag command. Burst mode starts with the DMA-start bit, so it takes the DMA wait (inferred). Whether bit 12 of the busy word means the same on a write is unknown | software expectation | gr4 `software/kernel/hq4-image-write.md` |
| Three ways put host pixels in with no DMA, none touching the geometry engines in the diagnostic: rectangle runs (six staged writes per run); the programmed-I/O block write (fill-mode block type 3: pairs of staged and executing character stores, one 32-bit pixel per 64-bit write, about 1.31 million writes a 1280 x 1024 frame); the burst write (block type 5: a pixel-command header per row, then 64-bit stores of two pixels, 655,360 stores and 1,024 headers a frame). All three share one raster-engine set-up (masks all ones, transfer size and counters, pixel format with component order ABGR, corners, pixel-processor command 3 for a write, PP1 fill mode, window origin 0, transfer control with the start bit last) | software expectation | gr4 `software/kernel/hq4-image-write.md`; `software/opengl/gl-commands.md` "Pixel images" |
| Whether the two host-interface control commands that set the scan width and the DMA type need host-interface microcode is unknown: the diagnostic runs after loading it, and the PROM, which loads none, sends only the formatter-mode write | unknown | gr4 `software/kernel/hq4-image-write.md` |

### 4.3 The simplest authentic NT path

**Shadow plus rectangle runs.** The refresher turns each dirty band into horizontal runs of one colour, merges equal runs
on adjacent rows into rectangles, and issues OpenBSD's six-write fill for each. It uses only the registers a working public driver (OpenBSD) already writes, and no microcode of ours.
It is an approximation of cost, not of behaviour: a desktop is many runs. The cost per frame is **unknown** and is the first
thing milestone 2 measures.

**Shadow plus a block write or DMA** is the same driver with a different push, and is no longer blocked on reverse engineering:
section 4.2 has both sequences. The burst write, two pixels per FIFO store, is the plain-FIFO candidate to replace the rectangle
runs if the two control commands of the last row above need no microcode; the DMA push needs the initialisation the PROM never
ran, the per-host entry form and cache flushes, and its board-side behaviour has been read from no board. The X server and the
public X.Org driver both write host images this way (observed, gr4), which is why it is the target. Neither is built before
milestone 2's measurement says the rectangle runs are too slow.

### 4.4 Boot-display backend

The console path is the fill and glyph sequences above. What the PROM leaves behind decides how much the backend must write
(gr4 `devices/mgras/prom-handoff.md`; a reading of the 6.5.7-era library that both PROMs link, a **software expectation**, apart from what is marked):

- **State left.** No host-interface or geometry-engine microcode (the host interface is initialised with zero engines); FIFO
  thresholds equal to OpenBSD's (observed in the 6.5.30 IP30 kernel object, inferred for the PROMs); video timing 1280 x 1024
  at 60 Hz for most monitor IDs and 72 Hz for IDs 1, 9 and 11, scanout main buffer page `0x240`; the cursor on; the DMA and page-list registers untouched.
- **Pixel format.** The PROM's text console leaves XMAP window ID 0 in 8-bit colour index mode. The backend therefore switches it
  to OpenBSD's visual: main mode `0x7a4` (PP1 select 1, index 0), the PP1 fill mode and fill mode on every draw, the packed colour,
  and the cursor off if it is to stay off. Colour masks, transfer masks and the draw-buffer pointer need no write. The write set is
  the part of `impact_setup` that the PROM state does not cover, not the whole of it.
- **Colour.** Packed colour has red in bits 7:0, green in 15:8 and blue in 23:16; the top byte is unused and is written as zero.
  The visual is single-buffered and draws into the buffer on screen (draw-buffer field 1, the page the PROM scans out;
  inferred, because the PROM's buffer-select constant is not held). A double-buffered visual must not be used. What format 4 of
  the main-mode word means for display is **unknown**, and that it is an RGB format is only inferred from the driver working on
  Octane hardware.
- **Serial console.** On an Origin, the shipped IO6 PROM 6.156 tests the first byte of `console` and returns on `d` or `D`
  before it prints anything or touches a board, and the install table has no other path to the board (**observed**: linear
  disassembly of the image; the board-graph setup was not traced). A serial console therefore leaves the board at power-on
  state, and a backend for it would have to bring the board up itself, from the library's five steps (link reset; host-interface
  initialisation with zero engines; raster back end with timing and colour map; raster state; textport). That is a source
  reading, not designed here; the first backend gives up. The Octane PROM initialises every board whatever the console, then
  blanks the console board (source reading; the shipped 4.17 image was not traced), so a backend there sets the display-enable
  bit of the first video-controller control word.

### 4.5 Firmware and microcode

OpenBSD loads no microcode, and neither PROM loads any (above), so text and rectangle fills need none: the PROM's own console
draws without it. Whether a host image write needs the host-interface microcode is the open row of section 4.2. Our own
position (replan decision 21 and section 5.1): we ship no SGI microcode. If a load turns out to be necessary, the driver reads
the file the user's disk-preparation step copied from the user's own IRIX media; it is not embedded and not published. The
SI Viz Console's patch carries the host-interface microcode and a 1600 x 1024 two-raster-engine video format file, which is the
only hint of a larger board.

### 4.6 What can test it

| Bench | What it gives | Rating |
|---|---|---|
| QEMU Origin 2000 (IP27), `-device sgi-mgras,slot=io3,product=si` | NT already boots here to the desktop (replan); the HAL needs only the widget mapping. The SI Viz Console is a shipped Origin 2000 option: the deskside and rackmount guides (007-3453-002, 007-3456-003) list it, in XIO slots 3 to 12 and at most one per system, supported from IRIX 6.4 patch 2379; the SGI 2100 guide lists it without a slot rule. That it is Solid IMPACT stays inferred, and no held manual maps XIO slot numbers to widget numbers, so `io3` and its widget are model choices | established (the option and its slot rule); inferred (that it is Solid IMPACT); approximation (the slot and widget) |
| QEMU Octane (IP30), SI by default | the authentic host, but NT there is emulator-only and needs work area K | approximation (NT on IP30) |
| iris | the project notes say iris carries an engine for this family; which machines take it and whether NT can boot there was not checked | unknown |
| Real hardware | none proposed | none |

The model-versus-driver rule of ruling 24 applies: when the driver written from OpenBSD and gr4 disagrees with the QEMU
device, the device is checked against those sources.

### 4.7 RE gaps

Requests 1 to 5 in section 10 are answered. What remains open: the board's side of the DMA (the entry-size selector and the
meaning of the mode-word bits are inferred or unknown), execute completion for a plain FIFO write, whether the host-image control
commands need microcode, the meaning of format 4, and what a serial console on an Origin leaves other than power-on state.

## 5. VPro (Odyssey)

### 5.1 Host interface

| Fact | Rating | Source |
|---|---|---|
| Widget part `0xc013`, manufacturer `0x23`. The kernel maps `0x401000` bytes; OpenBSD maps `0x410000` | observed; software expectation | odsy `software/kernel/kernel.md` "Attach and probe"; OpenBSD `odysseyreg.h` |
| Command FIFO at `+0x110000`, 32-bit writes only. Status at `+0x1064`: bit 17 command FIFO below low water, bit 15 above high water | software expectation | OpenBSD `odysseyreg.h`, `odyssey.c`; odsy `devices/buzz/README.md` section 11 ("agrees") |
| Display FIFO at `+0x400000`, 64-bit stores, a header word then a data word; its fill level is the low seven bits of `+0x106c`; OpenBSD waits for empty before each group of sixteen | software expectation | OpenBSD `odyssey.c`; odsy `devices/buzz/README.md` section 11 |
| Display writes (gamma ramp, 32 pixel-format entries, cursor, timing) all go through the display FIFO; an X server never stores to it itself, it asks the kernel by ioctl | observed | odsy `devices/display/README.md` "Scanout path" |
| Command stream: class-1 words naming a block number and operand count; a fill is a quad primitive with `Color3ub` and four `Vertex2i` words; sequencer set-up words in the form `((0x20 + r) << 24) \| 0x8000 \| value` | software expectation | OpenBSD `odyssey.c`; odsy `devices/buzz/README.md` section 11 |
| The reset sequence, interrupt set-up and flow control are the kernel's; OpenBSD does none of them and never touches interrupts or DMA | observed | odsy `software/kernel/kernel.md`; `devices/buzz/README.md` section 11 |

### 5.2 Frame buffer and DMA

| Fact | Rating | Source |
|---|---|---|
| The frame buffer lives in board memory in 16 x 16 pixel tiles and is addressed only through commands; the windows a client maps (`+0x000000`, `+0x100000`, `+0x110000`, `+0x118000`, `+0x120000`, `+0x200000`, `+0x220000`, `+0x400000`) are registers and ports | inferred (negative) | odsy `devices/display/README.md` "Scanout path"; `devices/buzz/README.md` section 9 |
| Host to board pixels by DMA: one 128-byte descriptor per piece, a 32-byte header plus up to twelve 16 KiB page entries, at most `0x24000` bytes a piece | observed (driver side); inferred (what the board does) | odsy `software/kernel/kernel.md` "Host DMA" |
| The kick is a pair of 64-bit stores to the command FIFO port, no separate register: first doubleword the id `0xe01` in the high word and the entry address's bits 47:24 in the low word, second the address's low 24 bits in the high word and zero in the low, each 24-bit half spread as 17 low bits in place and the next seven at bits 29:23. The address is the physical address of the 128-byte entry, and the page list names the data. One kick per entry, after a store of `0x800` to `+0x101c` clears the done flag | observed (driver side); inferred (that the board fetches the entry by its own DMA read) | odsy `devices/dma/README.md` "Kick, tag and address form" |
| Completion: after the last kick the driver sends block `0x25a` (`0x00010a5a`) with two operands, the slot or `0x8000` and `0x5a00` plus a 7-bit counter; the board writes that tag to a halfword in a host buffer (initial value `0xffff`), and a request that asked for an interrupt also needs the DMA interrupt. A client with no interrupts polls the halfword; the register-side completion is bit 11 of `+0x1014`. What the board does with the entry, the tag and the `0x8000` flag is not in any software | observed (driver side); unknown (board side) | odsy `devices/dma/README.md` |
| Address form: the host's physical address, unconverted, on IP30 and IP35 alike (no object calls a crossbar DMA translation); that the host chip accepts it as a widget's DMA address is a software expectation, and the node bits of an IP35 physical address start at bit 33 (position established, width unknown) | software expectation | odsy `devices/dma/README.md`; chips `platforms/ip35/xio-graphics-dma.md` |
| A DMA write needs a drawable binding that the PIO path does not; whether a write with none, as in a boot console, reaches the displayed buffer is unknown | unknown | odsy `devices/buzz/rectangle-write.md` |
| Host to board pixels by PIO: a primitive set-up, then chunks of 14 or 15 pixel words, each led by a word `0x00014000 \| (count << 10) \| id`, one 32-bit colour per pixel | observed | odsy `software/opengl/opengl.md` "The X server's image paths" |
| The id field comes from a per-visual format record: `0x11` for every 12-, 15- and 24-bit true-colour visual, so OpenBSD's lead word is that id. A block number (`0x170`) and one bare word (`0x71`) in the set-up are unnamed by any software; every sender sends them as a fixed pair, so the driver sends them verbatim, once for the first group and once per row | observed (id and the pair's presence); unknown (what the pair does) | odsy `devices/buzz/rectangle-write.md` |
| The shortest 32-bit rectangle write by PIO is the sequence OpenBSD's text console runs, restated for a rectangle: wait for status bit 17; state and settle words; the microcode entry select (`0x2900812f`); primitive begin; a ten-operand destination block (two corners and the depth); an anchor vertex; the pair; then per row the pair again and bursts of at most 14 pixel words, each led by `0x00014011 \| (n << 10)`; end; restore. A pixel is red in 7:0, green in 15:8, blue in 23:16, top byte zero. A rectangle wider than 16 pixels is cut into cells of at most 16: that is the shape that has run on real boards, and a wider single quad has no public driver behind it | software expectation; the count fields' exact use is unknown | odsy `devices/buzz/rectangle-write.md` |

### 5.3 The simplest authentic NT path

**Shadow plus PIO chunks first, DMA push after.** The kick and the address form are now written down (section 5.2), but a DMA
write with no drawable binding is unproven and the board's side of it is unread, so the first driver pushes by the PIO
rectangle write and adds the DMA push, as the X module does for large images, once a run shows it lands. The mode is
1280 x 1024 x 32, the only one OpenBSD drives and the one the firmware's built-in timing gives.

### 5.4 Boot-display backend

The command FIFO is enough: OpenBSD's fill is a quad and its glyph is a pixel-chunk draw with a colour per pixel, so an 8 x 16
glyph is over a hundred colour words. The backend keeps the cell backing store of section 3.3 and redraws whole cells. After a
PROM graphics-console install the board has the microcode loaded, the command-FIFO water marks set, flow control off, 1280 x 1024
scan-out with 60 Hz timing (72 Hz for `monitor=72hz` on variant-1 boards) and the cursor tables. OpenBSD relies on exactly that and
rewrites the rest itself: sequencer registers `0x20` to `0x35`, two transform tables, the raster blocks, the 32 display-mode words
at `0x2900` (all `0x905215a6`), the cursor control and the gamma ramp, so the backend does the same and none of it has to match
what the PROM left (observed in the PROM images; odsy `software/firmware/prom-board-handoff.md`). What the PROM leaves in the display-mode words,
the gamma ramp and the scan-out depth is unknown, and nothing then depends on it.

### 5.5 Firmware and microcode

| Fact | Rating | Source |
|---|---|---|
| Both boot PROMs carry the same VPro driver as the kernel: the IP30 PROM, and the IP35 PROM's inflated base-I/O image (the earlier reading that the IP35 PROM only names the board was wrong; it rested on a string search of the compressed image). Both hold the kernel's 27196-byte microcode array byte for byte | observed | odsy `software/firmware/prom-board-handoff.md`, `firmware-images.md` |
| A PROM does two separate things: a hardware scan resets every VPro board it finds and nothing more, and installing the graphics console then runs the full start-up (command-FIFO set-up, microcode load, timing and scan-out size, cursor tables, a stored command stream). The IP35 PROM prints "Installing Graphics Console..." after its board diagnostics in three published transcripts | observed | odsy `software/firmware/prom-board-handoff.md` |
| With a serial console (`console=d` on IP30) the scan still runs but the console install does not, so the board is reset and quiet: no microcode, no timing, no scan-out size. The link from the variable to the install method was not traced to the end, and the IP35 case was not examined | inferred | odsy `software/firmware/prom-board-handoff.md` |
| The kernel sends one built-in program to the sequencer at start-up (2048 instructions of 12 bytes, 27196 bytes in the array, identical on IP30 and IP35 across 6.5.22, 6.5.30 and two patches) and checks a board identity word first | observed | odsy `software/ucode/buzz_ucode.md`; `software/firmware/firmware-images.md` |
| A fuller 33528-byte program ships as a file; the kernel always loads the built-in array first and `gfxinit` then downloads the file. Substituting the file's first 2048 records for the array at start-up is probably safe, since the load path is hardware, but it needs the paging the library and kernel do for entries above record 1799. Whether the board accepts it is unknown | observed (what IRIX does); inferred; unknown | odsy `software/kernel/bringup-without-prom.md` |
| OpenBSD's driver has no microcode load, and requires the firmware to have set the board up | software expectation | OpenBSD `odyssey.c` |
| The PROM's reset and the kernel's differ, and both work on shipped boards: the PROMs skip the widget `+0x24` store and its 100 ms wait, the separate `+0x1004` master-widget store, and the last (bit 8) store and wait of the memory-configuration sequence; the IP35 PROM waits 200 ms after storing `0x200` to `+0x100c` where the IP35 kernel waits 1 s | observed | odsy `software/firmware/prom-board-handoff.md`, `software/kernel/bringup-without-prom.md` |

**What the NT driver does.** With a PROM-installed graphics console on either host, the driver inherits the state of section 5.4 and ships
nothing: the PROM's console install does the bring-up the kernel would do, and the microcode is the one both PROMs load. A loader that must also work
with a serial console needs the whole bring-up from the board's power-on state: odsy's ordered list (`software/kernel/bringup-without-prom.md`) takes
a reset (with host-chip calls on IP35 whose effects belong to the Bedrock and XBridge and are unknown here), a drain wait, command-FIFO
set-up with the microcode load, timing and scan-out, the stored command stream and the text state, with every delay written out. The two resets
differ (last row above), so copy one sequence whole, the kernel's or a PROM's, and do not mix them. That serial-console driver carries the 24 KB
array or the file, which is why it is a later and larger piece than the PROM-started case. The array is SGI's, so ruling 21 applies: the
disk-preparation step copies it from the user's media.

### 5.6 What can test it

| Bench | Notes | Rating |
|---|---|---|
| QEMU Octane2, V12 at `widget-11` only | NT on IP30 is emulator-only and work area K is not started | approximation |
| QEMU Fuel, V12 at XBridge widget 13 by default; Tezro and Onyx 350 at `widget-12` | IP35 HAL work first ([ip35 design](ip35-nt-platform.md)). The numbers agree with published captures (section 3.2), so the placement is no longer only a model choice | approximation |
| iris | the project notes say iris carries an engine for this family; which machines take it and whether NT can boot there was not checked | unknown |
| Real hardware | the owner's Octane2 takes VPro; a read on it needs an agreed plan that names each register and its side effects, and none is proposed here | none |

### 5.7 RE gaps

Requests 6 to 10 are answered. What remains open: the board's side of the DMA kick, entry and tag; what the unnamed pair of set-up
words and the count fields do; whether a wider-than-16-pixel quad works; whether a DMA write without a drawable binding lands on
screen; the interrupt routing on the host chips (the driver picks vector and target at attach, so it is not a property of the slot);
and the reset fields no software settles, where the rule is to write what the shipped code writes.

## 6. InfiniteReality (KONA)

No open operating system drives this board. OpenBSD, Linux and GXemul know only its widget identity (kona `AGENTS.md`).
Every register fact below rests on shipped IRIX binaries and published papers, so none rises above **observed** and
**software expectation**.

### 6.1 Host interface

| Fact | Rating | Source |
|---|---|---|
| Widget part `0xc102`, manufacturer `0x2aa`. A 16 MiB window: widget registers, a map RAM of 32-bit entries at `+0x100000` (one entry per 16 KiB page), host-interface registers at `+0x800000`, a flow-controlled alias of them at `+0xc00000`, the user command FIFO page at `+0xc10000` | observed | kona `devices/xg/README.md` "The rest of the window" |
| A command is a token word (0 to `0x1ff`) then payload words, no length field; a 64-bit store delivers two words, lower address first | observed (the software's contract) | kona `platforms/ir/architecture.md` section 2 |
| Attach and reset: widget control, interrupt destination, three vectors, error and water-mark registers, written in a fixed order; a one-bit reset pulse at `+0x800300`; the driver rewrites everything but the map RAM afterwards | observed | kona `devices/xg/README.md` "Attach", "Reset", "Pipe reset" |
| The credit layer is in the host's Hub, not in the pipe: per CPU slice a page register, a credit counter and a bias, with credits returned on crosstalk transaction 17. Polling the FIFO fill level is enough for one writer: the IO6 PROM drives the textport that way, and the kernel's textport polls as well as using the credit layer. Plan on a 1024-word FIFO (the level is read with mask `0x7fe`, one bit narrower than the first-generation interface's 2048, **inferred**); poll, then burst with burst size plus level under 1024. A second writer needs the credit layer or its own exclusion. An overflow sets the PIO-overflow bit (bit 10 of the host-interface interrupt status) and IRIX kills the pipe; what the pipe does with the lost words is unknown | observed (the software's behaviour); inferred (as a guarantee) | kona `platforms/ir/non-irix-driver.md` section 4 |
| The kernel uses three interrupt vectors (error, host-interface and engine). A polled driver can leave the host-interface interrupt masked after the reset, which enables only parity, but then polls the interrupt status and the ARM mailbox for DMA completion and ARM events. No shipped software runs polled | inferred | kona `platforms/ir/non-irix-driver.md` section 4 |

### 6.2 Frame buffer and DMA

| Fact | Rating | Source |
|---|---|---|
| No host-addressable frame buffer. Frame-buffer memory sits on the raster boards behind the geometry engines; the host reaches it through tokens and DMA | inferred (negative) | kona `platforms/ir/architecture.md` sections 1 and 3; `devices/xg/README.md` window table |
| DMA: pages mapped into the map RAM (16 KiB, size code 1), then a transfer-start token with the address as `(A >> 12)` and `(A & 0xfff) \| 0x9000`; no DMA engine is programmed by register. `0x9000` is the coherent bit plus page-size field 1 of the pipe's input-DMA offset register, so a driver sends it with every address | observed (names); inferred (effect of `0x9000`) | kona `platforms/ir/architecture.md` section 2; `platforms/ir/non-irix-driver.md` section 5 |
| The map RAM is 32-bit entries, one per page of the pipe's DMA space: a 28-bit frame number in 4 KiB units, an invalid bit, a 2-bit page-size code and an odd-parity bit. The 6.5-base driver's codes 0 to 3 are 4 KiB, 16 KiB, 64 KiB and 1 MiB, but the 6.5.30m driver writes `0x20000000 \| ((physical >> 14) << 2)` for every 16 KiB piece, so code 1 is the only code a valid entry carries there, and a driver written against it uses code 1 and 16 KiB pages only. The driver never sets the parity bit and leaves the parity enable set; whether the chip generates, checks or ignores parity is unknown, so copy the attach writes. Reset contents are unknown: the driver writes every entry before use | observed (the driver); software expectation (the codes) | kona `platforms/ir/non-irix-driver.md` section 5 |
| Address form from IP27's Hub: the physical address, unchanged, with the node number inside it (39:32 in M mode, 39:31 in N mode); the 28-bit frame field holds 40 bits of address exactly. Which widget receives the pipe's memory requests is named by a field of the widget's own control register, not by the address. On IP35 the node number starts at bit 33 | inferred (that nothing translates it); observed (the driver's arithmetic) | kona `platforms/ir/non-irix-driver.md` section 5; chips `platforms/ip35/xio-graphics-dma.md` |
| The X server writes an image with these tokens in order: load-GC (`0x129`, 13 words) and pixel-setup (`0x136`, 7 words); load-position (`0x12a`, 4 words); load-clip (`0x12b`, 5 words, a count of 1 then one rectangle); pixel-write (`0x139`: two header words, the x and y halfwords of the destination box (inferred), then the pixels with no count); pixel-finish (`0x13a`, one word). Pixels are an X ZPixmap, rows padded to words, 8-bit pixels four to a word with the first in the high byte (inferred) | observed | kona `platforms/ir/non-irix-driver.md` section 3; `software/xsgi/kona-ddx.md`; `devices/ge/GE.h` |
| The image threshold for a driver DMA request instead of FIFO tokens is 0x8000 bytes in the `kona.so` module and 0x9000 in the other three host modules, not 4096; it is skipped, and DMA never used, for one class of pixel format. An earlier figure of 4096 is in neither build | observed | kona `platforms/ir/non-irix-driver.md` section 3 |
| The depth changes the contents of the load-GC and pixel-setup words, not the token sequence. What each bit of those 20 words means is not decoded: a driver can reproduce the words IRIX sends for a visual, not derive them | unknown | kona `platforms/ir/non-irix-driver.md` section 3 |
| The X drawing tokens are routed in hardware and run on the geometry engines, so they need the engine microcode (`ge11.u`) and the slot table and distributor program (`geif.u`, `ged1b.u`) | observed | kona `platforms/ir/architecture.md` section 6; `platforms/ir/non-irix-driver.md` section 1 |

### 6.3 The textport

The pipe's EEPROM holds a display-only ARM program that answers one token with eleven sub-commands: blank, set colour index,
define a colour-table entry, set text position, fill a box, draw a point, move the cursor, re-initialise for a size, a liveness
word, a 1-bit glyph (header of six words: size, origin, advance), and a configuration report (observed, kona
`platforms/ir/textport.md`, `software/ucode/tport.md`). The kernel's console uses these through the command page. The IO6 PROM
selects a graphics textport as its console unless `console` starts with `d` (observed, chips `platforms/ip27/prom-console-input.md`).
The PROM drives it through the same words (observed, kona `platforms/ir/non-irix-driver.md` section 2, IO6 PROM 6.156; the IP35
PROM's console code was not read):

- Every command is plain 32-bit uncached stores to window offset `0xc10000`, one per word.
- Before each command it polls the fill level (`+0x800208`, masked with `0x7fe`) until it reads zero, **giving up after about 5000
  reads** with no delay between them, then sends the command whether or not the FIFO drained. It attaches no flow control, kicks nothing and
  waits for no reply after a command.
- It sends the same sub-commands as the kernel (blank, colour, palette entry, position, box with the low edges one pixel lower, cursor move
  with both coordinates rounded down to a multiple of 4, size, glyph). It has no sender for the liveness or configuration sub-commands. Which of these its character-cell
  routine issues per character, and in what order, was not traced.
- The kernel draws a cell by filling it first (background colour, a box over the cell, move, foreground colour, then the glyph), so IRIX never relies on the glyph for the
  background. The glyph command is **transparent** (inferred from the glyph routine, which expands bits into a mask), so **a driver fills the cell with a box first**, as IRIX does.
- The colour index is 0 to 4095 and a palette entry's three components are masked to 12 bits; the kernel sends 8-bit values shifted left by 2. This palette is the textport's
  own, kept in the ARM's RAM, not the X server's colour map. The pixel depth behind it is whatever the raster boards were set to: unknown.

That the textport needs no geometry microcode is inferred, and why a display-only program can draw is still open: its routines use the engine
ports and handler addresses of the geometry path, so the engines must hold code, and the best reading is that the EEPROM image carries a small engine
start-up program (kona `platforms/ir/non-irix-driver.md` section 2; a saved EEPROM image would settle it). So the textport depends on the EEPROM's
contents, not only on the ARM program.

### 6.4 The simplest authentic NT path

Two stages, because the textport is not a desktop.

1. **Text only, no microcode.** `HalDisplayString` and the bug-check screen use the textport: colour entries, glyphs, boxes. The
   board stays as the PROM left it. This is the boot-display backend and the first milestone for the family.
2. **Desktop: shadow plus the X server's pixel tokens**, with DMA above 0x8000 or 0x9000 bytes by module. The host loads **all four
   firmware files** (the ARM firmware, the slot table, the distributor program and the engine program), the way the IRIX loader does:
   the kernel's download is a stub that returns 0, and the loader is a user program (observed, kona `platforms/ir/non-irix-driver.md` section 1).
   The sequence is the loader's, copied in order: reset pulse in the host-interface reset, host access on, each file's sections stored by ARM
   address then by auto-incrementing data stores (the files are big-endian ARM images, so a little-endian host swaps each word; what the widget's
   byte-order control does to this path is unknown), the 56-word section directory last, the ARM unstalled, then the kernel's start request. It
   leaves the EEPROM alone. The ARM tolerates a missing engine program, but the engines do not work without all four for any host-driven
   drawing, so none can be skipped. The desktop also needs a flow-control layer or single-writer polling (section 6.1), the display tokens for
   colour map, gamma and window IDs, and the per-depth pixel packing. This is the largest driver in the set and comes last.
   **The textport does not survive this load**: after it, the textport's token reaches the ARM's buffer-configuration handler. Getting the textport
   back needs the ARM restarted from the EEPROM, which our emulators cannot model, so every screen drawn after the desktop driver loads, STOP screens
   included, goes through the X tokens (section 3.4).

A textport-only desktop (every dirty run as a box in an indexed palette) is possible without loading anything. It is an
approximation of the driver, and slow by the same arithmetic as IMPACT's fills. The loading question that would have justified it is answered (an NT
driver can do the load), so I do not recommend building it before the X path.

### 6.5 Boot-display backend

The backend sends the textport sub-commands through the command page, with the HAL's font as 1-bit glyphs, each cell filled with a box first. Needs: a bounded
wait on the FIFO fill level (`+0x800208`, mask `0x7fe`), which gives up after about 5000 reads as the PROM does and sends anyway; the box edge convention (the low edges
are sent one pixel lower than asked: observed); and colour entries for NT's sixteen text colours. After the desktop driver has loaded, the backend uses the
X tokens instead (section 3.4).

### 6.6 Microcode and the redistribution question

| Item | Rating | Source |
|---|---|---|
| Files the driver tools name under `usr/gfx/ucode/KONA` on the 6.5.30 media: the ARM firmware, two engine-side programs, the engine program and the EEPROM image | observed | kona `software/ucode/`; `references/irix-files.md` |
| The host downloads all four files itself, in the order ARM firmware, slot table, distributor program, engine program, then writes the section directory; the ARM finds the engine programs in the directory by tag | observed | kona `platforms/ir/non-irix-driver.md` section 1 |
| Text needs none of this | inferred | section 6.3 |

Position, from replan decision 21 and section 5.1: the driver may load the files as IRIX does and ships none of them. The
disk-preparation step copies them from the user's own IRIX media into the NT disk. The model accepts the load and does not run
the code. This is already ruled; I raise nothing new, and flag it only because the InfiniteReality desktop, and VPro with a serial
console, cannot start without SGI-copyrighted programs, where IMPACT and VPro behind a PROM-installed graphics console depend on
firmware state.

### 6.7 What can test it

| Bench | Notes | Rating |
|---|---|---|
| QEMU Onyx2 deskside (IR2) or rack (IR3, `io3`, second pipe `io7`) on the IP27 HAL | the authentic host; the IP27 HAL boots the Origin 2000 topologies, and the Onyx2 topologies are not in `tools/bootcheck` (unverified) | approximation (model) |
| QEMU Onyx 3000 G-brick topologies | IP35 hosts; not an NT target in the replan | out of scope |
| iris | the project notes say iris carries an engine for this family; which machines take it and whether NT can boot there was not checked | unknown |

### 6.8 RE gaps

Requests 11 to 15 are answered. What remains open: what each bit of the 20 load-GC and pixel-setup words means; what holds the ARM between the
reset pulse and the unstall; where the textport's engine handlers come from; the map RAM's parity rule and what the chip does with the page-size code;
the PROM's per-character command order; and byte order on a little-endian host.

## 7. Cross-family decisions

- **Order of bring-up responsibility.** Firmware first, driver second. The boot backends check state and never initialise
  (section 3.3 item 3). Every board's first backend assumes a graphics console, because that is the only case a PROM has started
  the board; a serial console leaves IMPACT at power-on state and VPro reset and quiet, and is a later, larger piece. This keeps
  microcode out of every first milestone.
- **Microcode.** One rule for all three: never embedded, never published, copied by the disk-preparation step from the user's
  media into the NT disk, named by a registry value. It does not need a new decision; ruling 21 and section 5.1 cover it.
- **Wired pages.** Each XIO graphics board costs one half of a 16 MiB wired pair on IP27. The IP27 design must state the
  count per configuration (replan 3.2); an Onyx2 with two pipes adds one page more.
- **DMA addresses.** All three boards present the host's physical address unchanged, so the Hub, crossbar and XBridge translate
  nothing and none of the Bridge family's mapped, direct or 64-bit forms is involved (chips `e55f6f15`). What differs is the board's own table: the
  InfiniteReality map RAM (16 KiB pages, code 1), VPro's 128-byte descriptors, IMPACT's translation table (64-bit entries on IP27,
  32-bit on IP30). The HAL's DMA code so far serves the Bridge and the IOC3, and has no call that hands a graphics widget a
  physical address with the node number in it (bit 33 up on IP35, bit 32 or 31 on IP27 by mode). Every DMA push waits on that; text does not.
- **After the desktop driver.** Every head's bug-check text changes drawing path once a video driver has run (section 3.4); none can
  rely on its PROM text path afterwards.
- **Polling.** All first versions poll. Interrupts stay masked, as the Newport miniport does.

## 8. What stays unverified

Everything in sections 4 to 6 is a reading of other people's reading. I confirmed OpenBSD's constants against the source I
fetched. I did not re-read any shipped binary, and I did not run NT on any of these boards. The 2026-11-25 answers were reviewed by
the graphics-architecture session, not by me, and I read them as pages. The STOP-over-desktop mechanism of section 3.4 is a design
with no run behind it, and its InfiniteReality half rests on inferences about the pixel-write token's two header words and on
word blocks nobody has decoded. The topology claims for QEMU come
from `docs/NOW.md` in the Launcher repository and are model facts, not hardware facts.

## 9. Order and the first milestone

| # | Item | Needs | Bench |
|---|---|---|---|
| 1 | IMPACT boot-display backend | ARC display node, IP27 HAL window mapping | QEMU Origin 2000 with an SI |
| 2 | IMPACT miniport, shadow and rectangle runs, desktop | 1; measure the push cost | same |
| 3 | InfiniteReality textport backend | 1's node format | QEMU Onyx2 |
| 4 | VPro backend, then miniport on IP30 | an IP30 HAL, or the IP35 HAL; a graphics console on either | QEMU Octane2, then Fuel |
| 5 | IMPACT DMA push | the HAL's XIO DMA addresses; the init the PROM never runs | same as 1 |
| 6 | InfiniteReality desktop | the four-file download, polling flow control, the 20 recorded pixel-setup words | QEMU Onyx2 |
| 7 | STOP over a running desktop, per head (section 9.2) | the matching desktop driver | the matching bench |

Why this order: the IP27 HAL is the only HAL that runs NT on a host that takes these boards today. IMPACT goes first because
its text and desktop paths need no microcode, the firmware does the bring-up, and OpenBSD already proves the sequences. The
cost is a bench question: the SI Viz Console is a shipped Origin 2000 option, so the configuration is real, though which XIO slot
and widget it took is not recorded and the board's authentic host (the Octane) cannot run NT. KONA text is next on the Onyx2, a real product on the same HAL, and needs no microcode. VPro waits for a HAL
on its hosts, the Octane2 or the Fuel. The two largest pieces, the InfiniteReality desktop and the IMPACT DMA push, are no longer
blocked on RE but are large and unproven.

### 9.1 First milestone: the HAL draws the kernel banner on an IMPACT board

Check file `origin2000-mgras-stop7b`, in the form of `origin300-stop7b`: the boot is the one-node Origin 2000 with the
IMPACT SI at IO3 (`-device sgi-mgras,slot=io3,product=si`; a shipped option, though the slot is a model choice), the NT ARC stage, and the system disk with `ql10wnt.sys` disabled, so NT prints its
banner and stops at 0x7B (the method `origin300-stop7b` uses; not yet run on the Origin 2000, so unverified). The test passes when:

1. the serial log shows the kernel banner and `STOP: 0x0000007B` markers in order, as the existing check requires;
2. `screendump` of the SI after the stop matches the check file's crop hash of the text region (the banner and STOP lines at
   the HAL's 8x16 font, no clock or counter inside the crop), taken with `bootcheck gate`;
3. the same image on the one-node Origin 2000 with no graphics board reaches the same serial markers in the same order, the
   backend having given up within its bounded wait (a regression check for headless machines);
4. `lint-mmio` passes: the backend lives in an `mgras` chip crate and the machine HAL crate issues no volatile access.

It does not need a miniport, a shadow or any DMA. It does need the ARC display node and the HAL's graphics-widget window.
The check discriminates: if OpenBSD's sequences do not draw on QEMU's board, the screen is blank and the hash differs. Per
ruling 24 that sends the model to be checked against OpenBSD and gr4, not the backend bent to the model. The PROM-state facts are now
recorded (section 4.4): the backend writes the switch to the 24-bit visual, and the check is what shows that is enough.

Milestone 2 follows as `origin2000-mgras-desktop`: the desktop at 1280 x 1024 x 32 under the miniport, crops of the Logon
Information dialog and the Start button hashed like `origin200-desktop`.

### 9.2 Acceptance: a STOP screen over a running desktop, per head

Owner requirement (section 3.4). For each head, after its desktop driver has loaded and a user has logged on, a deliberate bug
check (the HALs' `stop-test` feature, [hal-boot-display](hal-boot-display.md#debugging), set to fire after logon) must put the
blue STOP screen on the head. Each check is a boot check named for its machine, `origin2000-mgras-desktop-stop` and so on, and passes when:

1. the serial log shows the logon, then `STOP:` and the bug-check code in order, as the existing checks require;
2. `screendump` of the head after the stop matches the check file's crop hash of the STOP text region (white on blue, the HAL's
   font, no clock or counter inside the crop), taken with `bootcheck gate` and compared with the same crop from the boot-time STOP
   of section 9.1, so the post-driver path draws what the first path draws;
3. a second run is stopped during a desktop repaint, so the board has a command half sent when the bug check lands (section 3.4),
   and it still shows the text. A pass on the first run alone does not show the command-half hazard is handled.

| Head | Bench | Path under test |
|---|---|---|
| IMPACT | QEMU Origin 2000 with an SI | programmed-I/O block write, after the `mgras` miniport |
| VPro | QEMU Octane2, then Fuel | PIO rectangle write, after the VPro miniport |
| InfiniteReality | QEMU Onyx2 | X pixel tokens, after the miniport and its four-file load; the ARM is not modelled, so the textport cannot come back and the test fails if the backend tries it |

Each model draws what it is sent, so a pass on QEMU shows the sequences are well formed and the backend switches paths, not that real
boards accept them (the model-versus-driver rule of ruling 24 applies). The InfiniteReality row runs only when the model accepts
the four-file load, which is milestone 6.

## 10. RE requests

For the graphics-arch session. All sixteen were answered on 2026-11-25 and reviewed; each answer is folded into the section it
corrected, and the line under each request names the commit and what is still open. gr4 is the `origami-re` branch, so
`5914884` is its tip at review. Two new requests follow the list.

1. **IMPACT, DMA write.** The minimal sequence for a host-to-board image write on IP27 and IP30. **Answered**, gr4 `5914884`
   (`software/kernel/hq4-image-write.md`): the sequence, the per-host entry width and address form, and polled completion
   (section 4.2). Open: the entry-size selector (bit 22 of `0x040918`, inferred), the meaning of the mode-word bits 20 and 21.
2. **IMPACT, inline write.** The register sequence for writing pixels through the FIFO without DMA. **Answered**, gr4 `5914884`:
   rectangle runs, a programmed-I/O block write and a burst write, none using the geometry engine in the diagnostic. Open:
   whether the scan-width and DMA-type control commands need host-interface microcode.
3. **IMPACT, firmware state.** What the PROMs leave. **Answered**, gr4 `5914884` (`devices/mgras/prom-handoff.md`): section 4.4.
   Open: whether the shipped Octane PROM 4.17 behaves as the source does for `console=d`.
4. **IMPACT, pixel format.** The visual OpenBSD assumes. **Answered**, gr4 `5914884` (`devices/mgras/packed-colour.md`):
   section 4.4. Open: what format 4 means for display.
5. **IMPACT in an Origin 2000.** **Answered**, gr4 `5914884` (`devices/mgras/origin-xio-slot.md`): the SI Viz Console is a
   shipped option (section 4.6). Open: that it is Solid IMPACT (inferred), and which widget it took.
6. **VPro, IP30 handoff.** **Answered**, odsy `e4a086c7` (`software/firmware/prom-board-handoff.md`): section 5.4 and 5.5.
   Open: the console-variable path to the install method.
7. **VPro, bring-up without a PROM.** **Answered**, odsy `e4a086c7` (`software/kernel/bringup-without-prom.md`): section 5.5.
   Open: whether the board accepts the file program at start-up, and the reset fields no software settles.
8. **VPro, minimal pixel grammar.** **Answered**, odsy `e4a086c7` (`devices/buzz/rectangle-write.md`): section 5.2. Open: what the
   unnamed pair and the count fields do.
9. **VPro, DMA.** **Answered**, odsy `e4a086c7` (`devices/dma/README.md`): section 5.2. Open: the board's side.
10. **VPro, widget placement.** **Answered**, odsy `e4a086c7` (`devices/board/widget-placement.md`): section 3.2. Open: interrupt
    routing on the host chips.
11. **InfiniteReality, loading from an NT driver.** **Answered**, kona `4e14bb94` (`platforms/ir/non-irix-driver.md`): the host loads
    all four files; the kernel's download is a stub (sections 6.4, 6.6). Open: what holds the ARM between the reset pulse and the unstall.
12. **InfiniteReality, textport behaviour.** **Answered**, kona `4e14bb94`: the cell sequence, the transparent glyph, colour range
    and the PROM's bounded poll (sections 6.3, 6.5). Open: the PROM's per-character order, where the engine handlers come from.
13. **InfiniteReality, X pixel grammar.** **Answered**, kona `4e14bb94`: the token sequence, the packing, the display tokens, and the
    image threshold of 0x8000 (`kona.so`) or 0x9000 (the host modules), not 4096 (section 6.2). Open: the bits of the 20 setup words.
14. **InfiniteReality, flow control.** **Answered**, kona `4e14bb94`: the credit layer is the Hub's, polling suffices for one writer,
    plan on 1024 words (section 6.1). Open: the true FIFO size and what an overflow loses.
15. **InfiniteReality, DMA.** **Answered**, kona `4e14bb94`: map RAM entry layout, the `0x9000` bits, the address form (section 6.2).
    Open: reset contents and the parity rule.
16. **IP35 XIO DMA** (all three). **Answered**, chips `e55f6f15` (`platforms/ip35/xio-graphics-dma.md`): the physical address
    unchanged, with the node number from bit 33; the widget names its target in its own register (section 7). Open: the node field's width,
    and the widget-side address forms of IMPACT and VPro on IP35.

New, from the STOP-over-desktop requirement (section 3.4):

17. **InfiniteReality, a command cut short.** What the FIFO and the geometry engines do when a token's payload stops short and the
    next token follows, and whether zero padding recovers; the same for a VPro class-1 word and an IMPACT staged write. Decides whether
    a bug check inside a driver's write can be cleaned up by the miniport's reset routine.
18. **InfiniteReality, a minimal pixel-setup word set.** For an 8-bit and a 32-bit visual, the load-GC and pixel-setup words a
    miniport can record at start-up and a backend can replay, and whether a different visual's words work for text (kona's open
    question on the 20 words).
