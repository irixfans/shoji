# O2 PROM `firmware` segment (4.18): PS/2 keyboard and mouse driver (module keyboard-ps2)

Reviewed against the shipped segment; the reviewed pages are in the chips repository, platforms/ip32/prom-firmware-keyboard.md (commit 7e43e2f8).

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`, run-time addresses), from the
stock request trace of QEMU's `o2` (R10000 offering, console=d, AutoLoad=No) up to the first `Option? `, and from
running the stock decoder and layout routines under an instruction-level emulator (Unicorn, MIPS IV) against the
rebuild. Grades: **established** = read in the instructions and reproduced by the stock-versus-rebuild comparison;
**observed** = seen in the trace; **inferred** = what a name or value means; **not run** = read in the instructions,
never executed by the stock boot to the prompt, so only read, not compared. Defect claims that rest on an emulator run
(the fr_CH overrun) are graded from the instructions and were not re-run in review.

Rebuilt in `windo2/prom/firmware/src/{keyboard_ps2,keyboard_ps2_decode,keyboard_ps2_layouts,keyboard_ps2_regs}.rs`.
The module map names three of the 22 routines correctly (`install_ps2_nodes`, `keyboard_layout_lookup`,
`driver_record_hook_zero_state`). The others it names misleadingly: the routine called `ps2_send_command` waits for the
transmit buffer to empty, `ps2_reset_device` transmits one byte, `ps2_flush_input` sends the LED bits, `ps2_read_byte`
drains a port, `ps2_init_helper` and `ps2_setup_controller` are the keyboard and pointer driver's init, and
`ps2_init_all` is the driver entry the two nodes share. The rebuild names them by what they do.

## The ports (established, observed)

Two ports on the MACE peripheral block at `0xbf320000`: port 0 (the keyboard) and port 1 (the mouse), `0x20` apart.
Each has four 64-bit registers, always accessed as doublewords: transmit `+0x00` (write), receive `+0x08` (read; bits 7:0
data, bits 15:8 repeat the status), control `+0x10`, status `+0x18`. Status bits used: 3 transmit buffer empty, 4 receive
buffer full, 6 parity error, 7 framing error. A transmit writes control 0, waits 100 us, writes the byte, then writes
control `0x12` (transmit enable and clock enable, bits 1 and 4). The firmware never sets the interrupt enables.

One more read: `0xbf310000` and `0xbf310004` as two word reads (the ring-base register of the ISA block). Only the
word at `+4` is used: bit 4 clear means a received byte comes in "shifted" (see `RX_SHIFTED` below). On QEMU's `o2` the
bit reads 0, so the flag is 1 (observed).

## Commands and the retry rule (established)

`send_wait_ack(port, byte)`: wait for the transmit buffer (`wait_transmit_empty`), send the byte, then up to 400 polls
of the status, 250 us apart. A receive-full status takes the answer; an answer of `0xff` is ignored (idle line); an
answer of `0xfe` (resend), or when `RX_SHIFTED` is 0 a parity error in the status (the received byte is read and
dropped), sends the byte again, and so does running out of polls. At most three re-sends in all; then the result is
`0xffffffff`. A normal answer is `0xfa`. With `RX_SHIFTED` = 1 the received byte is read one bit low and bit 7 comes from
the parity-error flag.

`wait_transmit_empty(port)`: up to `0x5162` polls (2 us before each status read); while receive-full, 4 us, read the
byte (a keyboard byte also goes through the scancode decoder, its output dropped), 4 us. Ends when transmit-empty is
seen or the count runs out, then 2 us. `drain_input(port)`: 2 us, one status read; while receive-full (at most 24999
times): 2 us, read the byte (keyboard bytes decoded and dropped), 2 us, read the status. Both decode so that modifier
and lock state follow keys pressed while the firmware is busy.

## Keyboard, mouse set-up and probes

`probe_keyboard` (0x8101f740; run): drain port 0; send `0xf5` (disable) until the answer is not `0xaa`; no answer
(`0xffffffff`) returns 13. Else drain, then set scancode set 3: `0xf0 3`, `0xfa` (all keys repeat), `0xfc 0x14`
and `0xfc 0x76` (caps lock and num lock send make and break); returns 0. Stock calls through the word at `0x81054260` before the drain. The entry
stub stores 1 there (`0x8100007c`), and the routine it calls (`0x81002a60`) returns 0 at once.

`probe_mouse` (0x8101f6b4; run): drain port 1, send `0xf6` (set defaults), once more if the answer is not `0xfa`
(two sends at most, each with the retry rule); then, on `0xfa`, drain and send `0xf3 0x28` (sample rate 40);
returns 0, or 13 when the second answer is not `0xfa`.

`mouse_port_init` (0x8101f808; run, called from the pointer driver's init and whenever the mouse port shows an error
or answers `0xaa`): 250 us, drain, `0xf3 0x28`, 250 us, drain, `0xf4` (enable), then 20 times: 250 us and one read of
the receive register. `keyboard_port_init` (0x8101f8a4; not run): 250 us, drain, the set-3 sequence above, 250 us,
drain, `0xf4`. `set_leds(bits)` (0x8101f93c; run with 0): send `0xed`; if the answer is `0xfa`, send `bits & 7`.

## Tree nodes (`install_ps2_nodes`, 0x8101fe70; established, observed)

Run as the sixth entry of the install table (tag 1: under the root), after the serial installer in the rebuilt table.
It adds a keyboard controller (class 5, type `0x18`, identifier `pckbd`, length 7) always; if adding fails it reports
"pckbd ctrl" through the config-failure printer (stock then carries on with a null parent; the rebuild stops). The
keyboard peripheral (class 6, type `0x22`, flags `0x2a` = input, console in, read only) is added when the keyboard-node
flag is already set, or `probe_keyboard` returned 0, or the `nogfxkbd` variable starts with `1`; it gets the driver
entry as its driver, `keyboard_layout_lookup` runs, and the flag is set. Then a pointer controller (class 5, type
`0x17`, identifier `pcms`, length 4), and, when the pointer flag is set or `probe_mouse` returned 0, a pointer peripheral
(class 6, type `0x21`, flags `0x22`) with the same driver entry and the pointer flag set. All four have version 1,
revision 10 and affinity 1. The node-present flags persist across installs: a second tree build skips the probes.

The install table has one more PS/2 entry, the record hook (`0x810200c0`) with tag 0. The walker only runs entries whose
tag equals the one it was called with (1 from the top, an entry's own address when it recurses), so the tag-0 entries
never run from the table (inferred from the walker's code). The hook runs from the pointer driver's init
(see below), once per start of the drivers.

## The driver entry (`ps2_driver_dispatch`, 0x8101f160)

Called as (component, request); the request's first word is the operation, the pointer peripheral is told by type `0x21`.
Operation 0 (init): pointer, `mouse_init`; keyboard, `keyboard_init`. 1 open. 2 close (returns 0, nothing else). 3 read.
6 get-read-status. 7 poll. `0x10` ioctl. Others: status 7 (busy), returns 7.

- `mouse_init` (0x8101ebd0; run): when the pointer flag is clear: status 13, returns `0xffffffff`. Else the record
  hook, `mouse_port_init`, and once only (`RX_SHIFTED` still -1) the two word reads of `0xbf310000`/`0xbf310004` that set
  `RX_SHIFTED` (1 when bit 4 of the second is clear, else 0). Returns 0.
- `driver_record_hook_zero_state` (0x810200c0; run): clears 12 bytes at `0x81062318` (the mouse packet assembler's
  byte index, a skip flag and its three bytes) and stores 7 in the first byte. The assembler, `0x810200f0`, is the
  graphics console's; it takes each mouse byte and, per three, posts a movement.
- `keyboard_init` (0x8101ec98; run): when the keyboard flag is clear: status 13, `0xffffffff`. Else LED state 0, send
  those LEDs, modifier word 0. Returns 0.
- open (0x8101ecec; not run): keyboard: send `0xf4`; translation on unless the open flags have `0x1000`; the ring emptied.
  Mouse: send `0xf4`. Flags |= 8. Returns 0.
- read (0x8101ed84; not run): a mouse returns the count unchanged. A keyboard loops until the count is read: take in
  everything `poll_input` returns (translated, or raw into the ring), wait for a byte (idle poll) unless the open is
  non-blocking, and when the ring is empty return count asked less count left, else move one ring byte to the buffer.
  Finished, the count is restored and the result 0. An empty non-blocking ring leaves the count as it stood.
- poll (0x8101ef3c; not run): take in what is pending for either port; status 0 in the request; then the driver entry
  stores status 7 and returns 7 (stock answers a poll with busy; the idle poll ignores the result).
- ioctl (0x8101f03c; not run): `0x7402` empties the ring; `0x740d` waits (idle poll) while the ring's flag bit 1 is set;
  anything else, or a mouse: status 7, 7. Read status (0x8101f0f8; not run): a mouse: status 3, 3; a keyboard: the byte
  count in the request, status 3 and 3 when none.
- `poll_input(is_mouse)` (0x8101f250; not run): every call services the mouse port first: a framing or parity error
  resets it; while receive-full, 4 us, read: `0xaa` resets the mouse, any other byte goes to the packet assembler; an
  error resets it. A mouse poll then returns 0. A keyboard poll reads port 0's status; an error loops 0xfffff times,
  resets the keyboard, loops 0x40000; receive-full reads the byte: `0xaa` or `0xfc` (self-test result) resets the
  keyboard and returns 0; otherwise the byte is returned.

## Scancode translation (`keyboard_ps2_decode`; established in outline, inferred in detail)

Input is scancode set 3. `0xf0` marks the next scancode as a release. Codes of `0x8e` and above are ignored.
State: previous code, modifier word, LED word. Each key is a 12-byte record: scancode (halfword), flags, and four
NUL-ended strings: plain, shifted, control, alt. A map from scancode to record index (142 halfwords) is
set up by `keyboard_layout_lookup` and zero until then. Flags: 1 keypad, 2 letter, 4 modifier, 8 lock, `0x10` and
`0x20` caps lock recases an accented letter. Modifier word: 1 num lock, 2 caps lock, `0x18` alt, `0x60` shift,
`0x180` control.

Lock key press: LED word and modifier word xor the key's first two data bytes, and the LEDs are sent. Modifier key:
its mask is set on a press and cleared on a release. Other keys type on a press only: alt gives the alt string, else
control the control string, else the plain string (a plain string starting `0xff` names a function or cursor key
sequence: `ESC [ 001 q` to `ESC [ 012 q`, `ESC [ A B D C`), switched to the shifted string by shift on a letter or
other key (keypad keys: shift xor num lock), by caps lock for a letter, with the recasing for accented letters
under caps lock. The previous code is updated for every code under `0x8e` and for `0xf0`.

Layouts: `keyboard_layout_lookup` (0x8101ffb8; run) copies the default map, then, when `keybd` names one of
US, DE, FR, IT, DK, ES, de_CH, SE, FI, GB, BE, NO, PT, JP, fr_CH, D, d, F, f, sets the map entry of each key in that
layout's record range. D and d map to the de_CH range; F and f to fr_CH; an unknown name leaves the default; US has
no range. The ranges are off by two in the shipped table: each starts two records before its own keys, so it applies
the last two keys of the layout stored before it and misses its own last two (inferred from the table; the recorded maps show DE leaves
out its `+ *` and keypad `,` keys, which only the FR range, starting at them, sets). The range of fr_CH, F and f starts
at two placeholder records for scancodes 147 and 148, which the 142-entry map has no slot for. Stock stores those two
halfwords at `0x8106230e` and `0x81062310`, past the map's end at `0x81062304`. The second hits the high half of the
word at `0x81062310`, which the console code at `0x810201b4` and `0x810201f8` loads as a pointer (graded from the
instructions). The rebuild keeps the ranges as they are and gives the map two spare slots (149 halfwords) instead.

## What the stock boot runs, console=d

install_ps2_nodes, both probes, `ps2_driver_dispatch` init for both nodes (keyboard init sets the LEDs, mouse init runs
the hook, `mouse_port_init` and the `RX_SHIFTED` read), `keyboard_layout_lookup`; 122 PS/2 register accesses, all
matched request for request. Not run: open, read, poll, ioctl, read status, `poll_input`, `keyboard_port_init`, the
decoder (it runs under emulation only).

## Open items

- The `RX_SHIFTED` rule and its source bit are SGI's; on this model the bit is 0. What hardware sets bit 4 of that
  register is unknown.
- The out-of-range map writes (fr_CH, F, f) at `0x8106230e` and `0x81062310` are graded from the instructions; the emulator run that showed them was not repeated in review.
- Rebuilt paths that stock never ran have been read against the instructions, not run against QEMU.
