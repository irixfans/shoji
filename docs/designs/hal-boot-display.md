# The HAL's boot display

`HalDisplayString` carries NT's blue text screen: the kernel banner, the processor count, the HAL's own lines, the
dots while drivers load and the blue STOP screen. On Jazz machines the HAL paints it on whatever display the machine
has. This design does that for every head we have a backend for, with one text console and a small backend trait per
head, and keeps serial output in every case.

Grades follow the [replan's](../plans/replan.md): established, observed, software expectation, inferred, approximation
and unknown.

## Two layers

```
HalDisplayString -> Console (cells, cursor, tab, scroll, white on blue, the font)
                      -> Head trait (reset, fill, glyph cell, copy rows up)
                           -> Newport (REX3 commands)       crates/newport
                           -> Linear<Surface> (32-bit pixels) crates/hal-display; the RAD4's Surface in crates/rad4
                           -> GBE (8-bit colour index in 64 KiB tiles) crates/gbe
                           -> later: IMPACT, VPro, InfiniteReality
```

`crates/hal-display` holds the shared layer.

- **`Console<H: Head>`** owns the character grid (columns and rows from the screen size and the font's cell), the cell
  store (a byte a cell, in static storage the HAL supplies), the cursor, `\r`, `\n`, tab stops, wrapping, scrolling and the
  two colours: white on blue, the colours of NT's text screen. `reclaim` takes the head back and clears it to blue; the HAL
  calls it before the first string drawn after a video driver has had the display, which is how a STOP screen appears over
  a graphics mode. A head that can copy rows scrolls by copying; one that cannot says so and the console repaints every
  row from the cell store. A screen too big for the cell store (more than 240 by 100 cells) gets no console.
- **`Head`** is what differs between boards, at the level of "what can this hardware do cheaply":

  | Method | Meaning |
  |---|---|
  | `size()` | width and height in pixels |
  | `reset(back, fore)` | take the display: drawing state, the two text colours, clear to `back` |
  | `fill(x, y, w, h)` | a rectangle of the background colour |
  | `glyph(x, y, w, rows)` | one cell: background, then the set bits of `rows` (one byte a scan line, bit 7 leftmost) in the foreground colour |
  | `copy_up(y, w, h, by)` | move a block up by `by` scan lines; `Ok(false)` if the head cannot or should not |

  Colours cross the trait as RGB. A colour-mapped head loads its two entries in `reset`; a true-colour head packs them.
  The trait holds no pointer to pixels: Newport draws through REX3 command registers, and IMPACT and InfiniteReality
  through a command FIFO or a token page. A head returns `Fault` when the hardware stops answering and the console drops
  the rest of the string (serial still gets it). Locking is the HAL's: the console is not reentrant, so each HAL takes
  one `hal_display::lock::Lock` around `HalDisplayString` and the other display exports. The lock spins a bounded
  number of tries and then takes the lock anyway, so a bug check that finds the other processor stopped with it held
  still draws; it is safe at any IRQL because it never sleeps and never waits for a holder that cannot run.
- **`Linear<S: Surface>`** is the one generic backend for heads the CPU can store pixels into: width, height, stride and a
  32-bit pixel format (the bit position of each 8-bit channel), over a `Surface` that reads and writes 32-bit words at
  byte offsets. RAD4 is the first user. A VGA-style linear buffer fits it by supplying a `Surface`; a 16-bit or
  8-bit indexed buffer needs another `Format` and is not written.

The font is not in the repository. `osloader` reads `vgaoem.fon` from the NT CD and leaves the FNT resource in memory; the
loader block's `OemFontFile` points at it and the HAL copies the glyph rows out (`hal_display::font`, moved unchanged from
the Indy HAL; its header says where the font comes from and stays). Test fixtures build a synthetic FNT with no glyph data.

## Choosing the head

Real ARC firmware tells the OS what display the machine has: a `DisplayController` node in the configuration tree, with an
identifier and configuration data. We do the same. The shipped MIPS HALs appear to do likewise: eight of them hold display
identifier strings beside their `KeFindConfigurationEntry` lookup (inferred; the strings' use was not traced,
[research note](../research/hal-boot-display-shipped-hals.md)).

- **The stage owns discovery and bring-up.** devarc already drives the firmware console. For each machine it finds the
  head, brings it up the way the PROM it replaces would, and adds the node. The HAL never probes.
- **The HAL reads the node and picks a backend.** `hal_display::loader` walks the loader block's tree and returns the
  first `DisplayController`'s identifier and data. The HAL matches the identifier against the constants the chip crates
  export (the stage uses the same constants) and parses that chip's data. An identifier it does not know means serial
  only; so does no node, a node with bad data, a font the loader did not provide, or a head that does not answer.
- **Identifiers are the stage's text.** ARC leaves a controller's identifier free-form. Ours are `SGI-RAD4` (the Origin 200),
  `Newport` (the Indy; unchanged from the node that was already there) and `SGI-CRM, Rev B/C` (the O2's existing node). None
  of these was read from SGI firmware: approximation.
- **Configuration data** is the NT resource list the nodes already use, with one device-specific block of 32-bit words,
  version first. Each chip crate owns its block's layout and parser.

| Machine | Head | Node | State |
|---|---|---|---|
| Indy | Newport | `Newport`: REX3 base, size, depth, shadow | HAL on the shared console (observed on iris) |
| Origin 200 | PsiTech RAD4 | `SGI-RAD4`: frame buffer address in the Hub's I/O space, size, stride, depth, mode index | stage brings the card up, HAL draws (observed on QEMU) |
| Origin 200 with the QEMU VGA fixture, Origin 2000 | none | none | serial only: the fixture is no SGI display and nothing draws on it |
| O2 | GBE | `SGI-CRM, Rev B/C`: size, depth, tile list, view, shadow | stage brings the board up, HAL draws into the tiles (observed on QEMU) |
| Origin 300 | none | none | serial only |
| Octane2 with a V12 | VPro | `SGI-ODSY`: widget, window address, lane rule, size | the little-endian PROM starts the board (the bench stage can too) and the layer describes it, HAL draws solid quads through the command FIFO (observed on QEMU) |

### RAD4 on the Origin 200

The RAD4's 16 MiB BAR2 does not fit a Bridge device window, so the stage does what the HAL does at phase 1
(`bridge::pci::plan_big`, called as it is): BAR2 goes to PCI `0x30000000` and Hub big window 1 is aimed at slice 3 of the
Bridge. BAR0 goes behind the slot's device window, and the stage runs the register sequence `rad4.sys` runs
(`rad4::start`: bus interface, RAMDAC, the boot mode, clear) through the KX window. The boot mode is 1280x1024 at 60 Hz
(`rad4::BOOT_MODE`). The node carries the frame buffer's address in the Hub's I/O space (`0x50000000`) and the mode. The HAL
draws through the KX window at phase 0, before it has a wired page, and at phase 1 re-aims the same window at the same slice,
so the picture stays up. The sequence is the miniport's, which comes from the psitech repository's reading of the IRIX
driver; QEMU's model is the test bench (replan ruling 24).

### GBE on the O2

The stage already brought GBE up at 1024x768, 8 bits a pixel, and wrote its node (the block `gbe::parse_list` reads). The HAL
builds `gbe::display::Display` over `o2hw::Mmio`: it reads the tile list the node names (16-bit big-endian entries, the
upper half of each 64 KiB tile's address) and draws 8-bit colour indices into the tiles with 32-bit stores through KSEG1;
the shadow frame and the refresher belong to `gbe.sys` and are not touched. `reset` sets window mode 0 to 8-bit colour
index, loads colour-map entries 0 (background) and 1 (foreground) with the miniport's FIFO wait, and clears. A pixel is a
byte at `(tile base) + (y mod 128) * 512 + (x mod 512)`, leftmost pixel at the lowest address; the pixel order inside a
256-bit fetch is a software expectation (Linux's linear frame buffer works on O2s; crime `devices/gbe/gbe.md`, "Tile and pixel layout by depth" (2026-11-27)), not measured, and `gbe::PIXEL_ORDER` is the only place it lives. `gbe.sys`'s
`HwResetHw` stops its refresher without a lock or a wait, so a STOP after logon is not overwritten by a stale shadow.

## What the kernel asks of the geometry

Read in the NT 4.0 MIPS kernel's bug check screen (`ntoskrnl.exe`, service pack 1; the code around image offset `0xbcb0c`),
not from any source. After the register dump the kernel calls `HalQueryDisplayParameters` for width, height and the
cursor. If the width is 105 columns or more it prints the loaded-driver list as a second pane: for each driver it calls
`HalSetDisplayParameters(80, row)`, which places the cursor, then `HalDisplayString` with a line of at most 80 columns,
starting at row 1; it stops at the last row and finally puts the cursor back where the query found it. Below 105
columns the same code skips the list (read, not run). So the kernel formats for an 80-column pane and relies on the HAL
to honour the cursor call; reporting the real size is right, and the driver list that had run together at the right edge
of the 160-column RAD4 screen was a HAL that ignored `HalSetDisplayParameters`, not a missing wrap. The console already
wraps at the last column; `Console::set_cursor` keeps a requested position on the screen.

## Handing the display over

The Indy HAL's pattern, now every HAL's:

1. `HalAcquireDisplayOwnership(reset)` stores the video port's reset callback and marks the display as not the HAL's.
2. The next `HalDisplayString` (the kernel calls it for a bug check) calls `reset(cols, rows)` if one was given, then
   `Console::reclaim`, then draws. The reset callback is the miniport's `HwResetHw`: Newport's restores its 16 text
   colours; `rad4.sys` programs the boot mode again if the user picked another one, so the HAL's text fits the screen.
3. `HalQueryDisplayParameters` reports the console's columns, rows and cursor, and `HalSetDisplayParameters(column, row)`
   moves the cursor ([what the kernel does with them](#what-the-kernel-asks-of-the-geometry)).

## What later heads need

The [big-iron graphics design](big-iron-graphics.md) holds each family's facts and ratings; its section 3.3 lists what a boot
display backend needs and sections 4.4, 5.4 and 6.5 give each family's. Here is how that maps onto the trait, so none of it
changes the shared layer, except that the heads need to know a video driver has run (STOP screens after logon,
[big-iron section 3.4](big-iron-graphics.md#34-stop-screens-after-logon)): one default method the HAL calls after the miniport's
reset routine, which Newport, RAD4 and `Linear` leave as a no-op. It is all to be written from our reverse-engineering repositories (ruling 24), never from an
emulator's engine.

| Need | In this design |
|---|---|
| Find the board from the ARC node, no probing | the stage's node, a new identifier and data block in the chip crate |
| Map the window before any driver loads | the HAL builds the head over an `mmio::Io` at the widget's address (KX window), as RAD4's |
| Check, never initialise, the firmware's state, in bounded time | the head's `reset` does one bounded read first and returns `Fault` if the board is down: serial only |
| Text as filled rectangles and glyph rows | `fill` and `glyph`: for IMPACT six staged FIFO writes and the character-row registers; for InfiniteReality the textport's box and glyph tokens |
| Scrolling by repaint where copies are unreliable | `copy_up` returns `Ok(false)`; the console repaints from its cell store |
| No mode switch; ownership reduces to colours | `reset` loads the two colour entries; the miniport's reset callback restores them |
| Callable at any IRQL, in a bug check | polled FIFO waits in the head, no allocation; the HAL's one lock |
| Columns, rows and cursor | `Console::size` and `cursor` |

What an MGRAS (IMPACT) head concretely needs, in addition to those rows:

1. The widget's register window at phase 0: its address and the byte order of its words through the `xio` layer (Crossbow
   on the Origin, HEART on the Octane). Not built.
2. The command path: where the host writes commands, how it learns the FIFO has room (a bounded wait), and when a primitive
   has finished. Completion is unknown in the sources read.
3. The colour model: 8-bit indexed through the XMAP is inferred from one PROM trace, 32 bits a pixel from OpenBSD, so which
   `reset` loads is open until a source settles it.
4. What the firmware leaves behind and whether it must be set again: unknown for the Origin 2000's PROM, so the stage cannot
   claim to bring the board up until that is read.
5. Which of these our reverse-engineering repositories grade established and which only observed; anything not established
   gets an approximation note in the head, not a guess in code.

## Debugging

A feature of each HAL (`stop-test`), off by default and off in every shipped build, bug-checks once the video port has taken the
display (`HalAcquireDisplayOwnership`): at once on the Indy, 15 s of clock ticks later on the Origin 200 and the O2 so that win32k has set
its mode first. The kernel then prints its STOP screen through `HalDisplayString`, which takes the display back from the video
driver exactly as a real driver fault would. Serial gets the same text. `tools/bootcheck/boot`
takes `BOOT_SCREEN` (seconds) for screen dumps of the boot text.

## Acceptance

- Host tests: the console against a recording head (cursor, tab, wrap, scroll by copy and by repaint, reclaim, a dead head,
  a screen that does not fit, a placed cursor), `Linear` against a memory surface (packing, glyph, fill, copy), the Newport
  head's REX3 writes, the loader walk with an identifier, the RAD4's data block and text, the GBE head over a byte-addressed
  memory (tile addressing across tile boundaries, colour entries, glyph, copy) and the lock (free, held by a frozen owner, waited for).
- Boot checks stay green: `origin200-desktop`, `origin200-mp-desktop`, `origin2000-desktop`, `origin2000-mp2-desktop`,
  `origin200-net` and `indy-desktop`, and `o2-desktop` if O2 code changes.
- Notebook entries with serial logs and screen dumps: the Origin 200's mid-boot screen on the RAD4, one deliberate STOP
  screen, and the Indy's boot screen after the move; the O2's boot screen and STOP screen on the GBE; the Origin 200's STOP
  screen with the driver list in its second pane.

## Unknown

- Whether a real RAD4 keeps its picture while the HAL re-aims the big window (the QEMU model does), and the byte order of a
  32-bit store into BAR2 on a little-endian CPU on real hardware: the HAL uses the same 32-bit stores as `rad4.sys`, so it
  is only as right as the driver is.
- The identifiers real SGI firmware reports for these controllers.
- Two processors drawing at once: the lock is host-tested and the HALs take it, but no run made two processors interleave, and
  its wait bound (2^26 tries, on the order of a second) was chosen, not measured.
- Whether a real O2 leaves the same tile list and window mode that the stage writes.
