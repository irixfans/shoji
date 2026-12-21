# O2 PROM `firmware` segment (4.18): the text terminal on the framebuffer

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`, run-time addresses), from the
console=g request trace of QEMU's `o2` (to the idle menu) and from running the stock routines under an
instruction-level emulator (Unicorn, MIPS IV) against the rebuild. Grades: **established** = read in the
instructions and reproduced by an emulator run of the stock routine against the rebuild on the scenarios below;
**observed** = seen in a trace; **inferred** = what a name or value means; **not run** = read, never executed by
either stock boot. 4.8 was not read.

Rebuilt in `ip32/prom/firmware/src/{gfx_terminal,gfx_terminal_regs}.rs`. The driver that opens it and calls its write
is in `spec-fw-gfx-driver.md`; the glyph, background-fill and window routines it calls are the toolkit's, the ten display
operations it draws through are the display module's.

## The display record (established)

One 0x1a64-byte record, at `0x8106fd70` in stock, holds both the terminal's state and the fields the toolkit reads of the
display (the pointer's position, buttons and callback at `+0xc` to `+0x18`, the size, the font table, the mode byte). The
rebuild keeps SGI's offsets: they are constants in `gfx_terminal::off`. Stock's pointer word (`0x8105ed00`) always holds the
record's address; the rebuild has `display_address()`. The record's size, 40 line pointers plus 40 line buffers, is the gap
to the next static (`0x810717d8`), which fixes it independently.

| Offset | Meaning |
|---|---|
| `+0x00` | display operations table (0 until the display is probed) |
| `+0x04` | device handle (the render engine's address) |
| `+0x08` | font table (four 12-byte entries: glyph bitmaps, entry table, line height (halfword), descent (halfword)) |
| `+0x0c`..`+0x18` | pointer x, y, buttons, callback (the toolkit's) |
| `+0x1c`, `+0x20`, `+0x24` | the logo's width 494, height 237 and run-length data |
| `+0x28`, `+0x2c` | screen width and height in pixels |
| `+0x30` | pixels per text line (17, or 20 in the window modes) |
| `+0x34` | the pen's height above a line's bottom (4, or 6) |
| `+0x38` | whether control characters 1 and 6 draw (0, or 1 in the window modes) |
| `+0x3c`, `+0x40` | palette indexes of the background and of the text (the text's is black or white by the page colour) |
| `+0x44`, `+0x48` | copies of the text and background indexes that `ESC [ 0 m` restores |
| `+0x4c`, `+0x50`, `+0x54` | the page colour's red, green, blue |
| `+0x58` | mode byte: 0 draw as bytes arrive, 1 redraw everything and the frame, 2 not yet switched on, 3 graphics in use (terminal idle) |
| `+0x59` | parser state: 0 text, 1 after ESC, 2 in a CSI sequence, 3 after "CSI space" |
| `+0x5a`, `+0x5c` | left and bottom of the text area, in pixels |
| `+0x5e`, `+0x60` | rows and columns (40 by 80; 20 by 80 in the window modes; reduced to fit) |
| `+0x62`, `+0x64` | cursor row and column, 0-based, row 0 at the top |
| `+0x66`..`+0x6e` | five halfword parameters; the fifth is also the parameter count (see below) |
| `+0x70` | flags: 1 cursor hidden, 2 window list reset, 4 wrap at the right edge, 8 redraw pending, 0x10 tall layout |
| `+0x72` | attribute bits OR-ed into each cell: `0x100` underline, `0x200` reverse, `0x400` overline, `0x800` bold |
| `+0x74` | 40 line pointers, row 0 first |
| `+0x114` | 40 line buffers of 0xa2 bytes: length (cells), dirty byte, then 80 two-byte cells (attribute byte, character) |

Line pointers are assigned from the end: the last row gets the first buffer. Reordering lines moves pointers, not cells.

## Screen modes (`select_mode`, 0x810309a0; established, all three on both screen sizes)

`0x4702` (also any value not listed): 17-pixel lines, pen 4, 40 rows by 80 columns, colours (9, black or white), flags
`&= ~5`, `|= 4`. `0x4703`: 20-pixel lines, pen 6, special glyphs on, 20 by 80, background 10, flags `|= 5`. `0x4705`: `0x4703` and
flags `|= 7`. Each clears the window list (toolkit), then shrinks the rows by 4 until `lines * rows < height - 90` and the
columns by 8 until `columns * 9 < width - 96`, and copies the colours into the restore pair.

## Geometry (`init_geometry`, 0x81030890; established)

Clears the attribute, sets the mode byte to 1, centres the text area (left = `(width - 9 * columns - 4) / 2`, bottom
= `(height - lines * rows - 4) / 2`; in the tall layout `(height - lines * rows - 66) / 2 + 50`; halves round toward zero),
homes the cursor, stores the logo size and data pointer, and gives each of the 40 line buffers length 0 and dirty 1.

## Colour map (`init_colormap`, 0x81030270; established, 201 palette calls)

Called once the display answers its size. Through operation 2 (handle, index, red, green, blue): indexes 0 to 7 (black, red,
green, yellow, blue, magenta, cyan, `240,240,240`); `0x33`..`0x3a` the icon colours; `0x23`..`0x27` the grey ramp (42, 85, 128,
170, 213); 8 and 14; 9 and 10 the page colour (the `pagecolor` variable, else `96,96,112`), also stored at `+0x4c`; 20 to 32 the
tinted pairs; `0x60`..`0xff` a 160-step background ramp (`r = (0x5f0000 + 0x8199 i) >> 16`, `g` with `0xb800`, `b` from `0x8f0000`
with `0xb333`); `0x30`..`0x32` the tagline yellow, logo purple and logo shadow. Then the text colour: black when the page
colour is nearer white (see the driver spec), else white, stored at `+0x40` and `+0x44`. The tables are in `gfx_terminal.rs`.

## Fonts (`init_fonts`, 0x81032834; established)

Four entries at `0x810717d8` (the rebuild keeps its own table): bitmaps and entry tables at `0x8105b970/0x8105ca0c` (17 pixels,
descent 4), `0x8105cffc/0x8105d054` (20, 4), `0x8105d08c/0x8105dfec` (23, 5), `0x8105e2e4/0x8105ea08` (14, 3), pointed to from
`+0x08`. The data is SGI's, committed under `ip32/prom/data` (`assets.d/gfx.txt` places it).

## Writing bytes (`write`, 0x810329b8; established)

`write(buffer, count)` returns 0 without a display driver (operations table pointer 0) or when the suppress word (never set) is
non-zero. A mode byte of 2 first calls operation 0 with (handle, 0) and goes to mode 1; a mode byte of 3 and a first byte
other than ESC clears the toolkit's windows and redraws the console window (the window part when flag 8 was set), clearing
flag 8. Each non-zero byte then goes through the parser; zero bytes are skipped. At the end it refreshes the screen and returns 1.

Parser: in state 0, a byte below `0x20` or from `0x80` to `0x9f` is a control character: ESC (`0x1b`) enters state 1, CSI
(`0x9b`) state 2, others go to `control_char`; any other byte is a character. State 1: `[` enters state 2, anything else is
the `ESC x` command. States 2 and 3 take digits (accumulating decimal into the current parameter), `;` (next parameter) and any
other byte as the final byte of the sequence. The sequence's parameters (all five halfwords, the count and the state) are
cleared after the final byte, except after a space (state 3 is kept).

## Control characters (`control_char`, 0x810326b0; established)

1 and 6 draw the special glyph (only when `+0x38` is non-zero) and set or clear the overline attribute (1 draws first,
6 clears first); 7 rings the empty bell; 8 backs the cursor up one column and truncates the line there; 9 moves to the next
multiple of 8 (at the right edge wraps or stops at the last column); 10, 11, 12 feed a line and return the carriage; 13
returns it. The others are ignored.

## ESC commands and control sequences (established)

`ESC D` line feed, `ESC M` reverse index (scrolls down at the top). `CSI n A/B/C/D` move up, down, right, left by
`max(n, 1)`, clamped to the area (`D` is ignored in mode 3); `H` positions at 1-based row and column, clamped; `J`
erases (0 cursor to end, 1 start to cursor, 2 everything; 2 sets the mode byte to 1, empties the lines and homes); `K` erases in the line (0 to
end, 1 to cursor, 2 whole line); `L` inserts and `M` deletes a line at the cursor (the last line is reused); `m` sets
attributes (0 reset colours and attribute, 1 bold, 4 underline, 7 reverse); `h` and `l` set and reset modes: 25 cursor
shown/hidden (`h 25` clears the hidden flag, `l 25` sets it), 32 text mode `0x4702`, 33 and 34 `0x4703`, 35
`0x4705` and graphics (mode byte 3), 37 wrap on, 39 redraw pending, 40 draw the framed window; `l 37` leaves only the wrap bit of
the flags. Sequences with a `?` introducer are not understood: the `?` is taken as the final byte and the digits after
it print as text.

## Drawing (established; the calls and their arguments are compared)

A character lands in the line buffer and, when the line is clean and the mode byte 0, is drawn at once: a filled cell in the
background (or text, when reversed) colour, the pen moved, the colour set, then the toolkit's glyph routine (underline and overline add glyphs 2 and 5). `refresh` draws
each dirty line (or all of them in modes 1) as a filled row and its cells, then the cursor block, then in mode 1 the bevelled
frame and outlines; it ends by setting the mode byte to 0. Scrolling uses operation 7 (copy a rectangle) when the display module has
it, otherwise marks lines dirty.

## Verification

41 scenarios (`tests/gfx_terminal_stock.txt`, recorded by `tests/record/gfxterm.py` in the retools container with stock's
display operations and toolkit replaced by logging stubs): the order and arguments of every display-operation and toolkit call, and
the whole display record afterwards (control sequences, scrolling, wrap, tabs, erase, modes, attributes, small screens, a
suppressed write, no driver, mode 3). The rebuild matches all of them (`gfx_terminal::tests`).

## Open items

- A sequence with more than 4 parameters writes past the parameter halfwords into the flags, the attribute and the line
  pointers (stock behaviour; not reproduced by a test, only by the same code).
- Meaning of flag 2 and of the second mode-byte value in the toolkit is the toolkit's.
- The four routines at `0x81032c00` to `0x81032c34` (rows getter, two setters the driver's ioctl uses, and the private vector's
  display getter) are filed under power-off-reset in the module map and are rebuilt here.
