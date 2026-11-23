# Spec: the graphical menu toolkit (gui-toolkit module)

Status: rebuilt in Rust (`windo2/prom/firmware/src/gui_toolkit/`), compared with the stock routines
under Unicorn. Not yet run in a full console=g boot (needs the display driver groups).

Grades: **established** = checked by running the stock routine and the rebuilt one side by side
(`windo2/prom/tools/gui_compare.py`) or read from the data; **observed** = seen in the stock g-boot
request log; **inferred** = from reading the code only; **not run** = no stock path reached it.
Addresses are run-time addresses in the 4.18 `firmware` segment. Everything below is in our own words.

## 1. What the module is

75 stock functions at 0x8103b780..0x81048d28 (in five blocks) draw the graphical console's windows:
buttons with pictures, labels, message dialogs with Accept/Cancel/Continue buttons, a one-line text
field, a panel, and the welcome screen with the O2 logo behind everything. The console=g boot to the
idle menu runs 38 of them; the console=d boot runs none (established from the execution trace).

All drawing goes through the display driver's operation table (section 3). The toolkit never writes
the framebuffer or a register itself.

## 2. State

| Item | Stock address | Rust |
|---|---|---|
| window list head: first window (+0), last window (+4) | 0x81072140 | `widgets::LIST` |
| display device record pointer | 0x81072148 | `console_open::CONSOLE_DISPLAY` (slice 1) |
| the record's operation table, handle | 0x8107214c, 0x81072150 | `device::OPS`, `device::HANDLE` |
| where the next label goes (x, y) | 0x81072154, 0x81072158 | `text::LABEL_X`, `LABEL_Y` |
| mode word; the toolkit owns bit 16 (no logo) and bit 17 (user asked for none) | 0x8107215c | `menu_loop::CONSOLE_MENU_MODE` (slice 1) |
| firmware-running flag, set to 1 by the entry code, tested by the pointer routine and the driver | 0x81054260 | `start::RUNNING` |

`init` (0x8103caa0) is called by the display glue with a device record, or with 0 to ask the private
vector's entry 8 (SPB private vector, +0x20) to build one; with 0 it also stores the pointer routine
as the record's pointer hook (+0x18), with a record it clears the hook (established, both paths).
It copies the table and handle, empties the list, zeroes the label position, and sets the no-logo
bit when `sgilogo` is unset or starts with `n`, the user bit is set, or the screen is under 700 rows.

### Display device record (words the toolkit reads or writes)

| Offset | Meaning |
|---|---|
| +0x00, +0x04 | operation table pointer, handle |
| +0x08 | font table pointer (4 records of 12 bytes: bitmap base, entry table, line height (u16), descent (u16)) |
| +0x0c, +0x10 | pointer x, y (screen coordinates, y from the top) |
| +0x14 | last button bits |
| +0x18 | pointer hook, called as hook(dx, dy, buttons) before the windows see the event |
| +0x1c | logo row length in pixels (494 on the O2) |
| +0x20 | logo rows (bits 0..19), flag bits 29 and 30 pick the two large layouts |
| +0x24 | run-length logo data |
| +0x28, +0x2c | screen width, height |
| +0x58 | component type byte (3 = display console), written by the menu loop |
| +0x70 | flag halfword; bit 1 is cleared when the toolkit closes the windows |

Pointers inside the font table must be real (loadable) addresses: the glyph routine adds the entry's
bitmap offset to the base and hands the result to the driver unchanged. Icons, the dialog marks and the
tagline are not: those are named by stock address and read through the assets blob (inferred contract
for the display groups; it is how this code is written).

## 3. The driver operation table (offsets from the table pointer)

All calls pass the handle first. Established from the toolkit's calls and the stock table at 0x8105f1d4.

| +0x04 | `colour(index)` | palette index for the following fills and bitmaps |
| +0x08 | colour-map entry (index, r, g, b) | not used by the toolkit |
| +0x0c | `fill(x0, y0, x1, y1)` | rectangle in toolkit coordinates (y up); the fifth word is passed on the stack |
| +0x14 | `move(x, y)` | pen position for the next bitmap |
| +0x18 | `blit(&Blit)` | 1-bit bitmap in the pen's colour |
| +0x24 | `cursor(x, y)` | hardware pointer |

`Blit` (18 bytes, word-aligned): data pointer; width, height; x and y pen offsets (signed halfwords);
advance; reserved (0); stride in halfwords. Rows are big-endian halfwords, bottom row first, most
significant bit leftmost. The rebuilt code calls the table entries as `extern "C"` o32 functions.

Observed in the stock g-boot log: the table's fill writes `height - y` into the CRIME rendering
engine's coordinate registers, and the first 1024 colour writes of the log follow the gradient
formula of section 6 exactly (also at two later places in the log).

## 4. Windows

A window is a malloc'd record (the allocator is `error`, 0x8103d108: on failure it prints
"error: cannot malloc space for standalone gui" through the panic routine and returns 0).

Common header: +0 next, +4 previous, +8 parent (0 for none), +0xc kind (halfword), +0xe flags
(halfword), +0x10 x0, +0x14 y0 (the bottom edge), +0x18 x1, +0x1c y1, +0x20 state, +0x24 handler.
New windows go to the head of the list (so the list's last entry is the oldest and is drawn first).

Kinds: 0 button, 1 label, 2 dialog, 3 text field, 4 panel. Handler events: 1 draw, 2 free, 4 click.

Flag bits: 0 repaint the background and the windows below when the window is taken down; 1 disabled
(greyed, not clickable); 2 clickable; 3 redraw when the pointer enters or leaves; 4 modal; 5 default
button (room for the return mark); 6 flat bevel.
State bits: 0 the pointer is inside, 1 a button went down inside.

| Kind | Size | Fields beyond the header |
|---|---|---|
| button | 0x3c | +0x28 click callback, +0x2c its argument, +0x30 picture (icon stock address), +0x34 caption, +0x38 caption colour |
| label | 0x30 | +0x28 colour (halfword), +0x2a style (halfword), +0x2c text copy |
| dialog | 0x5c | +0x28 text field, +0x2c..+0x34 three button slots, +0x44 text, +0x48 kind (icon and colour), +0x4c flags, +0x50 result, +0x54 centring width, +0x58 text height |
| text field | 0x40 | +0x28 buffer, +0x2c size, +0x30 style, +0x34 caret x, +0x38 length, +0x3c first character shown |
| panel | 0x28 | header only |

### Functions (stock address, role)

Established unless marked. "Run g" = executed by the console=g boot.

- 0x8103d580 `new button(x, y, w, h)`: flags clickable+hover, rectangle x..x+w-1, y..y+h-1. Run g.
- 0x8103d510 button handler: draw, free, and on click `callback(button, argument)`. Run g.
- 0x8103d798 draw button: face colour 0x26 (0x27 while the pointer is inside), four one-pixel rings from
  small colour tables chosen by the state bits, flat flag or disabled flag; then the icon centred and the
  caption centred; a default button adds the return arrow and mark (two bitmaps) and a short line. Run g.
- 0x8103d61c caption: widens the button to the left to hold the text plus 20 pixels. 0x8103d67c picture
  (takes the icon as its second argument; slice 1's call dropped it, fixed). 0x8103d684 caption colour.
  0x8103d68c default button: room for the text plus 39 pixels, growing right or left. 0x8103d71c grey
  out / enable. 0x8103d760 flat on/off. 0x8103d78c callback and argument.
- 0x8103cce0 link a window at the head, 0x8103cd04 take down (unlink, free through the handler, repaint
  the gradient behind it and redraw the windows that touch the area when flag 0 is set, then replay the
  pointer state), 0x8103cc24 free all, 0x8103cc80 free all and empty the list (also clears device flag
  bit 1) (run g), 0x8103d464 draw one, 0x8103d48c draw all oldest first (run g).
- 0x8103ce0c move a window; its children follow, but in x they move the opposite way (stock behaviour,
  kept; callers only ever move y). 0x8103cec4 centre one window over another. 0x8103cf2c repaint flag.
- 0x8103cf3c, 0x8103cff0, 0x8103d040 hit tests: does a horizontal or vertical segment, or a point, touch
  a window; the rectangle test checks the four edges and a corner.
- 0x8103d148 pointer event (dx, dy, buttons): moves and clamps the pointer, calls the hook, then updates
  every window's state from the pointer and the button bits (bits 0..2 all set means no button); on
  release inside a pressed window with the clickable flag it sends draw then click; a modal window ends
  the pass after clearing the hover state of the rest. Run g (called with no movement from the take-down).
- 0x8103d4e4 screen height, 0x8103d4f4 screen width. 0x8103cb9c logo-off query. 0x8103cbb4 set the
  user's no-logo bit. 0x8103cbd0 move the pointer. 0x8103caa0 init (section 2). Run g.
- 0x8103c70c panel (centred), 0x8103c6c0 its handler, 0x8103c7a8 grey fill, 0x8103c818 dialog border
  (grey centre inset 4, four rings: dark bottom/right, light top/left). Not run.
- 0x8103c2d0 three-ring box (the icon frame and the text frame of dialogs). Not run.

### Message dialog

- 0x8103bec8 `new dialog(text, kind, flags)`: skips leading newlines; flag 1 centres the text, flag 2
  uses the small font (style 2, else style 3); the window is the text size plus 101 by 59 pixels but at
  least 350 wide, centred horizontally and placed at two thirds of the free height. Modal. Run g (power-on
  message).
- 0x8103bbe8 handler: draw, or free the field, the three buttons and itself. 0x8103c068 draw: border,
  the kind's colour box (colours 0x14,0x16,0x18,0x1a,0x1c) with its 32x32 icon centred (bitmaps from the
  assets blob), the field and buttons, the text box and the text (draw lines, starting 72 pixels in). Run g.
- 0x8103bde0 `add button(dialog, caption)`: captions Continue, Restart, Stop, Cancel, Accept (0..4);
  the first button grows the dialog by 20 pixels each way; slot placement 0x8103bc94 (right to left,
  75 wide, 8 apart); 0x8103bd9c is the buttons' callback (marks "pressed" and the slot number).
- 0x8103c500 resize by (dx, dy), half each side, and re-place the buttons; 0x8103c5fc add a text field.
- 0x8103b780 `message(text, buttons, kind, flags)`: on a display console (or flag 4 with a graphical menu)
  builds the dialog and its buttons from the list (entries below 1000 are caption numbers, 1000 makes the
  last button the default, 0x3e9 names the button Esc answers with, a negative entry ends the list); on a
  text console it prints the text (centred when flag 1) and answers from one key, Esc giving the
  recorded answer, anything else 0. With no button list the text path stops. 0x8103b954 run the dialog
  until a button is pressed (flag), a key arrives (Esc answers; with a field, the field takes keys and
  Enter ends) and then take it down. 0x8103ba24 / 0x8103bac8 message with and without a parent window;
  0x8103bb04 prompt with a text field (Accept/Cancel); note the stock prompt takes the dialog down twice
  and, with no parent, reads the words at addresses 0x10..0x18 (kept as is). Not run in g.

### Pictures

Icons are layered 1-bit pictures (spike-prom-assets: object {w, h, x offset, y offset, layers}, layers
{colour, x, y, w, h, bitmap}); the six menu items' pictures are `icons::button_image(item)` (stock
addresses 0x81057498, 0x810578a0, 0x81057bd4, 0x81057f70, 0x81058320, 0x81058630). 0x810486c0 draws an
icon layer by layer: pen to (layer x + x + icon x offset, layer y + y + icon y offset), colour, blit.
Run g (the six menu buttons).

## 5. Text

0x8104629c draws one glyph and returns its advance: codes 0..6 use the box-drawing font (style 1) at
entry number = code; others use the requested style; entry number = code - 0x20, or - 0x42 for codes with
the top bit set; a smaller code draws nothing and returns 0. The entry table holds 8-byte entries
(bitmap offset in halfwords, width, height, x offset, y offset (signed bytes), advance). Established over
all codes 0..7 and 0x1f..0x7e, 0x80, 0x90, 0xa0, 0xe9, 0xff in the four styles. Run g.

0x8103efe8 draw a string; 0x8103f054 draw until the advances reach a limit; 0x8103ef3c width up to the
first newline; 0x8103efc4 line height; 0x8103f0e8 widest line and total height (height = lines x line
height + 2 per line - 2; runs of newlines count once); 0x8103f1e8 draw lines from (x, y), each centred
in a given width when that is nonzero, stepping down line height + 2 per newline. 0x8103dc90 blits a
bitmap of a given size at the pen. 0x8103ed80, 0x8103edf0 label origin and label (copies the text,
colour 0, handler draws at the label origin), 0x8103ed94 its handler, 0x8103eec4 its draw. Run g.

## 6. The text field

0x8104110c new field (height = line height + 18, from style bit 0: font 2 else font 0), 0x81041060
handler, 0x81041830 draw (well, text, caret), 0x810411c4 set buffer and size, 0x810411e8 set text
(clamped to the size), 0x81041260 redraw text (scrolling), 0x81041568 key, 0x81041750 caret (a
two-pixel bar in colour 4, erased with 0x1e). Not run in g. Keys: 8 and 0x7f take the last character,
0x15 empties, -1, 10 and 13 return 1, typeable characters (ctype bits 0x57) are added while the length is
below size - 2. Established over 3 styles and 90 keys.

## 7. Welcome screen (0x81048a10, run g)

The gradient fills each row y (0 at the bottom) with palette index `(0x600000 + y * step) >> 16`, step =
0xa00000 / (height - 1) (0x461a0; observed three times in the g log). Then, unless the logo is off, in
colours 0x32 then 0x31:

- logo shadow (colour 0x32) at (logo x + shadow dx + 10, base + base dy + 0x42), tagline glyphs
  (0x8105ffbc index list, 8-byte entries at 0x8105ff24, bitmaps at 0x8105fc90; colour 0x30) with the pen
  at (text x + tag x, tag y + 0x32), logo (colour 0x31) at (logo x, base + 0x50), "W   E   L   C   O   M
  E     T   O" in style 2 at (text x + 5, text y - 6) in 0x32 and at (text x, text y) in 0x31.
- The run-length logo draws a row at a time: alternating gap and run lengths, each run one fill
  (0x81048780); 0x8104887c skips whole images.
- layouts: logo row length under 601 (the O2): screen narrower than 1051: text x 0x41, y 200, logo x
  0x1bd, tag x 0x208, tag y 0; wider: text x 0x96, y 200, logo x 0x212, tag x 0x208, tag y 0; base and
  deltas 0. Larger logos: base = (256 - rows) / 2, logo x = (width - row length) / 2 + 50, text y =
  base + rows + 100, tag x 0x244, tag y = base - 20, text x 0x96, and with flag bit 30 the shadow image
  is the second one in the data (shadow dx -10, base dy 14), with bit 29 shadow dx -7, base dy 11.

## 8. Contracts the display groups must keep (inferred from this code)

- the table entries are called as `extern "C"` functions; `fill` gets its fifth argument on the stack;
- the device record layout of section 2; the font table holds real addresses;
- `console_open::CONSOLE_DISPLAY` is the record pointer and the toolkit's init writes it;
- slice 1's menu loop passes the picture to `gui_toolkit_fn_03d67c(button, picture)` (commit 1ad6dfb).

## 9. Open items

- Not run in a full boot: the dialogs, fields, panels and the large-logo layouts ran only under the
  comparison tool; the g boot exercises init, the welcome screen, buttons, labels, the power-on dialog
  and the pointer routine.
- The stock pointer routine calls its own hook field; with 0x8103caa0's 0 path that field holds the pointer
  routine itself, which would recurse. Both calls are kept; nothing in the g boot takes that path.
- The stock prompt (0x8103bb04) with no parent reads memory at 0x10..0x18; kept.
- Whether QEMU's O2 draws the hardware cursor from the 0x24 operation: not looked at.
