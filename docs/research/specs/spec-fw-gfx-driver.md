# O2 PROM `firmware` segment (4.18): the CRM display driver and the console glue

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`, run-time addresses), from the
stock request traces of QEMU's `o2` (R10000 offering; console=d to `Option? `, console=g to the idle menu) and from
running the stock routines under an instruction-level emulator (Unicorn, MIPS IV) against the rebuild. Grades:
**established** = read in the instructions and reproduced by an emulator run of stock against the rebuild, or by a
trace comparison of the rebuilt firmware; **observed** = seen in a trace; **inferred** = what a name or value
means; **not run** = read in the instructions, never executed by either stock boot. 4.8 was not read.

Rebuilt in `windo2/prom/firmware/src/{gfx_crm_driver,gfx_crm_driver_regs,gfx_console_glue}.rs`. The terminal the driver
writes through is in `spec-fw-gfx-terminal.md`; the display operations table the driver reaches the framebuffer
through (the GBE routines) and the toolkit are other modules.

## What the driver is (established)

SGI's CRM driver is the console driver of the graphics head of the O2: the display controller node of the
configuration tree, a driver entry the console opens through, and a text console drawn by the terminal. Everything
it draws goes through a table of ten display operations (initialise, set colour, set a palette entry, draw a line,
move the pen, draw a glyph, copy a rectangle, ask the size, move the cursor) reached from a record the display
module hands out; the driver never writes a framebuffer register itself.

## The tree nodes (`install_crm_display`, 0x8102f8d0; established, run by both boots)

The installer reads the low word of CRIME's identification register (`0xb4000004`, a 32-bit read).

- `0xa0`: sets the revision byte to 0 and adds nothing.
- `0xa1`: adds a controller (class 5, type `0x15`, flags `0x50`, version 1 revision 10, affinity 1) under the parent it is
  given; its key is a running count of display controllers (zeroed at each scan of the install table); reads the render
  engine's revision word at `0xb5000400` and, by bit 0, writes the 15 bytes `SGI-CRM, Rev B` (bit clear) or
  `SGI-CRM, Rev C` (bit set) into the node's identifier, with identifier length 14; stores the revision byte (1 or 2);
  gives the node the driver entry `crm_driver_dispatch` (0x8103003c) through the component-key routine; then adds the
  monitor peripheral (class 6, type `0x1f`, no identifier) under the controller. A failed allocation prints the usual
  "Cannot malloc ... component of config tree" with the name `CRM` or `Monitor`; for the controller stock then stores
  through address `0x10` and faults, the rebuild returns.
- anything else: nothing.

The record is the second of the install table (after CPU, cache and memory) with parent tag 1 (the root). Its third word
is the display's probe, `display_probe` (0x8102fae0); the console choice (`select_console`) looks for the first record
with a probe to decide whether a display driver exists (established; `config_tree_core::InstallRecord::probe`).

## The driver entry (`crm_driver_dispatch`, 0x8103003c; established)

`dispatch(component, request)` switches on the request's first word: 0 start, 1 open, 2 close, 4 write, 0x10 ioctl; any
other operation sets status (request word `0x20`) to 7 and returns 7. A started console runs op 0 once (observed in both
boots): it clears the open count and returns 0 (0x8102fd90, an "empty stub" in the module map).

Request fields used: `+4` unit, `+0xc` buffer or ioctl code, `+0x10` count or ioctl argument, `+0x20` status, `+0x2c` flags
(bit `0x1000` write-protected).

**Open** (0x8102fda4): a write-protected open fails with 7. Otherwise `prepare_display` (below), then `open_unit(request, 0)`.

**`open_unit`** (0x8102fdf0): unit other than 0 gives 20. A second open (open count non-zero, not forced) only counts.
Otherwise it clears the opened flag and runs `init_display`; with no display it drops the count, sets the environment
variable `gfx` to `dead` and fails with 8. On success it sets `gfx` to `alive` (first if the variable was unset, then again
unconditionally), sets the opened flag and counts the open. Returns 0.

**Close** (0x8102ff04): resets the open count when it is 1. Returns 0.

**Write** (0x8102ff2c): needs the opened flag (else 20). Calls the device-ioctl entry with descriptor 0, request `0x740d`
(a console synchronisation) and then the terminal's write with the request's buffer and count. Returns 0.

**Ioctl** (0x8102ff8c): needs the opened flag (else 20). `0x6701` stores the request's argument as the terminal's jump
buffer (the window redraw leaves through it), `0x6702` stores it as the caption text of the console window's button,
`0x7404` with a zero argument reopens (`open_unit(request, 1)`: the display is initialised again); anything else gives 7.

## Bringing the display up

**`display_probe`** (0x8102fae0; established, run in the g boot): with a pointer it stores the display operations
table's address there and allows the next probe; with none it hands out the render engine's address (`0xb5000000`, used as
the device handle of every operation) once, and before that, on a CRIME `0xa1` when the firmware is not on its first
start, runs the display module's full bring-up.

**`init_display`** (0x8102fb70; established, run in the g boot): the first call, or any call with the `again` argument,
sets the display count to 0 and walks the install table for a record with a probe. For each: probe with none; a zero
handle means "not now" and the probe is called with a scratch pointer to rearm it; otherwise the handle is stored in the
display record, the record is given the operations table, operation 8 asks the size (two words), operation 0 is called
with (handle, 1), the size is stored in the record (width at `+0x28`, height at `+0x2c`) and the terminal's colour map
is set up. Returns 0, or -1 when no record gives a display. A repeat call without `again` does nothing.

**`prepare_display`** (0x8102fce0; established): points the stdio sink (`set_print_state_word`) at `driver_print_char`
(0x8102fca4, which sends a byte to the serial port, a carriage return first for a line feed) and returns whether a
display exists: the first time it runs `init_display` and `init_terminal`, records the answer in the display-driver-present
flag the console choice reads, afterwards it only makes the display the toolkit's current one.

**`gfx_crm_driver_fn_02fd64(bytes, count)`** (established; the stock console writer's route to the display): the
terminal's write; returns 1 if it took the bytes, 0 if there is no display driver.

**`gfx_crm_driver_fn_02f8a0(previous)`** (0x8102f8a0; not run): calls ARCS GetMemoryDescriptor through the firmware
vector (vector word `0x48`). The module map files it under the display driver; its callers are in the memory
descriptors' restart path.

## Colour helpers (established, Unicorn vectors in `tests/gfx_misc_stock.txt`)

- `hex_byte(a, b)` (0x810300e0): the byte two characters name; digits and lower-case letters only (a capital letter is
  not a digit: it counts as 0); a second character that is not a digit leaves the first's nibble alone.
- `page_color` (0x81030170): the `pagecolor` variable as three such bytes, red, green and blue, none when the variable
  is unset. Reads six characters even if fewer are set.
- `contrast_color(r, g, b)` (0x810301e4): 0 (black text) when the colour is nearer white than black by the squared
  distance (`128,128,128` is nearer white, `127,127,127` nearer black), else 7.

## The console glue (0x810200f0 to 0x810202fc; module `gfx-console-glue`)

- `gfx_console_glue_fn_0200f0(byte)` (not run in either boot): collects PS/2 mouse bytes, three to a packet. The packet
  is a move when bits 4 and 5 of the first byte equal the sign bits of the second and third bytes (shifted); the move is
  passed to the toolkit's pointer routine as (dx * 2, -dy * 2, buttons), the buttons being bits 0 to 2 rearranged and
  inverted (`(b0 & 1) << 2 | (b0 & 6) >> 1) ^ 7`). A packet that disagrees sets a flag that drops the next byte, so
  the collector finds the packet boundary again. Established against the stock routine on 12 sequences.
- `gfx_console_glue_fn_0201a4()` (not run): idle poll of the pointer device: if its file entry wants idle calls (flag `0x80`
  of the entry's flags) it sets the entry's request to 7 and calls the entry's driver.
- `gfx_console_glue_fn_0201f4()` (not run): when the console is a display, opens `pointer()` and, if that works and no
  pointer was open before, gives the toolkit its range (five eighths of the width and three eighths of the height, in
  eighths of the screen).
- `gfx_console_glue_fn_020290()` (run in the g boot, at the power-on message): makes the display the toolkit's current
  display, selects the console-window text mode (`0x4705`), draws the banner, sets the display's mode byte to 3 (graphics) and
  calls operation 0 with (handle, 0).

## What the stock boots run

- console=d: the installer, the start entry (`crm_empty_stub`), the dispatcher. Nothing is drawn.
- console=g (to the idle menu): in addition `display_probe` (both forms), `init_display`, `prepare_display`, `open_unit`,
  open, write (through `gfx_crm_driver_fn_02fd64`), `page_color` (the variable is unset), `contrast_color`, and the terminal and
  glue routines marked in `address-map.d/gfx.txt`.

## Verification

- The d boot, with the driver's skip window removed (`check.sh d ... gfx-crm-driver`): requests identical (529661), RAM
  stores identical, console identical.
- The g boot cannot run on the driver alone (it needs the display module and the toolkit); the driver and the
  terminal were checked by reading and, for the terminal, by the emulator comparison in the terminal spec.
- Unit tests: hex pairs (196 vectors), contrast (12), page colours (9), mouse packets (12), all recorded from the stock
  routines under Unicorn (`tests/record/gfxmisc.py`).

## Open items

- The toolkit's current-display variable (stock `0x81072148`) is what `console_open::CONSOLE_DISPLAY` stands for: it is
  written by the toolkit's set-display routine, not by the driver.
- The ops-table address the probe stores comes from the display module (`gbe_display::display_ops_table`), and the
  full bring-up from `gbe_display::display_init`; both are stubs here.
- What a request's status 20, 7 and 8 mean to callers is not read; the values are reproduced.
