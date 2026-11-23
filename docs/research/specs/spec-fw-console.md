# O2 PROM `firmware` segment (4.18): serial console, console input ring, console open, signals, timeout, power-on message, autoboot check and the System Maintenance Menu

Reviewed against the shipped segment; the reviewed pages are in the chips repository, platforms/ip32/prom-firmware-*.md (commit 41f1dda3).

Trace and emulator results are model behaviour, not hardware.

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`, run-time addresses),
from the stock serial transcript and request trace of QEMU's `o2` (R10000 offering, console=d, AutoLoad=No)
up to the first `Option? `, and from running the stock routines under an instruction-level emulator
(Unicorn, MIPS IV) against the rebuild. Grades: **established** = read in the instructions and reproduced by
an emulator run of stock against the rebuild; **observed** = seen in the capture or trace; **inferred** = what a
name or value means; **not run** = read in the instructions, never executed by the stock boot to the prompt.
4.8 was not read.

Rebuilt in `windo2/prom/firmware/src/{console_serial,console_input_ring,console_raw_output,console_open,power_on_message,signals,timeout_timer,autoboot_check,menu_loop}.rs`.
The module map's names are kept. Two of its descriptions mislead: `console_is_serial_query` (0x81017220) answers "is the console the display" (false for the serial port), and
`menu_signal_handler` does not reinstall its signal: it sets the timeout signal (14) to ignore (see Menu).

## The serial bytes to the first `Option? ` (observed, reproduced)

The capture is 217 bytes. The rebuilt power-on message and menu code, on top of the existing stdio, produce the same 217 bytes:

    \n\r \n\r \n\r  (24 spaces + 1 space)  Running power-on diagnostics...  \n\r \n\r
    \r\n  \r\n  System Maintenance Menu  \r\n  \r\n
    1) Start System \r\n  2) Install System Software \r\n  3) Run Diagnostics \r\n  4) Recover System \r\n  5) Enter Command Monitor \r\n
    \n\r  Option? 

The power-on text goes through the buffered writer (LF CR), the menu lines through the unbuffered writer (CR LF),
the prompt again through the buffered writer. There is no clear-screen sequence because the clear helper
only sends it when descriptor 1 answers "terminal" and the serial console does not (established).

## MACE 16550 serial driver (`mace_16c550.c`, 0x81009560 to 0x8100a2a0)

### Ports and registers (established)

Two 16550s on the ISA window. Register `n` of port `p` is at `0xbf390007 + 0x100 * n` (p = 0) or `0xbf398007 + 0x100 * n`
(p = 1): byte accesses, one register per 0x100 on the last byte lane. Registers used: 0 data (divisor low with DLAB),
1 interrupt enable (divisor high with DLAB), 2 FIFO control, 3 line control, 4 modem control, 5 line status, 7 scratch.
Each port also has a record in a table (0x81055230, 9 words per port: the eight register addresses, then the address of
the port's input ring); the rebuild computes the addresses.

### Hardware initialisation, `serial_hw_init(unit)` (0x81009cb4; observed in the trace, established)

In order: two 32-bit stores of 0 to `0xbf310004` then `0xbf310000` (the ISA ring's first doubleword, the
same for both ports); line control := 0x80 (divisor latch open); scratch := 0x18; divisor low byte; divisor high byte
(register 1); line control := 3 (8N1); interrupt enable := 0; modem control := 3 (DTR, RTS); FIFO control := 7 (enable,
clear both). Then the unit's input ring is emptied (read and write cursors back to the start; the flag word is
kept). The divisor is computed twice, both times as `0x1c2000 / (baud * 16)` (signed; a zero divisor traps with a
break 7). 9600 baud gives 12, 19200 gives 6, 115200 gives 1.

### Baud table and selection

The table (0x81055278) is 110, 300, 1200, 2400, 4800, 9600, 19200, 38400, 115200. A rate is "valid" when the text parses (the
decimal-or-hex-prefix converter) to a table entry; `baud_validate(s)` returns `s` itself or null. `baud_next_higher(b)` returns the
first entry from the second one on that is above `b`, else 110 (the first entry is never compared; not run).

`serial_configure_port(unit)` (0x81009ae0, established): asserts `unit < 2` ("unit>=0 && unit<NPORTS", line 364), reads `console`,
then picks the variable: port 0 reads `dbaud`, port 1 reads `rbaud` (default string "19200" when unset); when `console` is
the text "d2" the two swap. The text is validated; when valid it is parsed into the port's baud word and accepted if the rest of the
string is empty. Otherwise the default is used (9600 for port 0, 1200 for port 1) and, once the environment table pointer
is set (after env_init), `\nIllegal dbaud value: %s\n` (port 0) or `...rbaud...` (port 1) is printed with the validated pointer, so a
bad value prints `<NULL>` and a parsable-but-trailing one prints itself. The stock boot (dbaud 9600, rbaud 19200 from the defaults) takes the
accepting path for both ports.

### Receive

`serial_rx_byte(unit)` (0x81009f58, established, observed): reads line status once. Break (bit 4): the port's baud rises to the next table
entry, `serial_hw_init` runs again, and `\n\n<%d-8N>\n` is written with the raw console writer. Framing, parity or overrun (bits 3, 2, 1): nothing is read and
the result is 0; under `VERBOSE` a message for each set bit is written raw (`\nn16c550 framing error\n`, `...parity error\n`, `...overrun error\n`).
Otherwise data ready (bit 0): the data register is read and the result is `0x100 | byte`; none gives 0. The two callers treat the
result differently: `serial_poll_receive` stops on a zero low byte (so a received NUL ends it) while `serial_read` stops on a zero
word.

`serial_poll_receive(req)` (0x810095e4) feeds each byte to the ring's receive handler, then sets the request status to 0. `idle_poll` calls it for each open
port (the request flag 8 marks "open"); it ran in the boot with a null result.

### Transmit

`serial_tx_byte(byte, unit)` (0x8100a074, observed): while the ring has XOFF held (flag 2) call `idle_poll`; then loop on line status bit 5 (0x20, transmit holding register
empty) calling `idle_poll` between reads; then write the data register. Every character of the capture goes through this routine, one status read and one data write per byte.
`serial_tx_raw(byte)` (0x8100a120, not run) does the same on port 0 with no `idle_poll`, and sets the ports up first if they never were. It is what the raw console
writer ends in.

### The request and the driver entry (established)

The device layer hands the driver a request record; the fields the driver uses: +0x00 operation, +0x0c buffer address (or the ioctl code), +0x10 byte count (or
the ioctl argument), +0x20 status, +0x24 unit (the component key), +0x2c flags (bit 2 non-blocking, bit 3 open, bit 12 write-protect).
`serial_driver_dispatch(component, req)` (0x81009a18) switches on the operation: 0 init, 1 open, 2 close (returns 0), 3 read, 4 write, 6 read status, 7 poll,
0x10 ioctl; any other operation sets status 7 and returns 7.

- **open** (0x81009560): unit out of range (negative or at least the port count) gives 20; the write-protect flag gives 7; otherwise set the open flag, configure the port and initialise the hardware, return 0.
- **ioctl** (0x81009658; code in +0x0c, argument in +0x10): 0x7401 sets or clears ring flag 1 (control characters pass through); 0x7402 empties the ring; 0x7404 re-runs open (speed change); 0x7405 sets or clears ring flag 4
  (raw input); 0x740d waits (idling) while the ring holds XOFF. Every other code asserts UNIMPLEMENTED (mace_16c550.c line 199) and returns 0. (Not run; reproduced against the stock routine.)
- **read** (0x81009788, mode 1): per wanted byte: drain the UART into the ring through the receive handler, then (blocking) idle until the ring is not empty; if still empty (non-blocking) the request's count becomes the bytes read so far; else take a byte. On completion the count is restored.
- **write** (mode 2): `serial_tx_byte` for each byte; count restored. Any other mode sets status 7.
- **read status** (0x810099b8): count := bytes in the ring; none sets status 3 and returns 3.
- **init** (0x81009900): with no request the first call sets the port count to 2; with a request it does nothing when its count word equals the last init argument, else records it. Then both rings are cleared (0x818 bytes: two 0x40c-byte records) and every port is configured and initialised.

### Config-tree nodes (`build_serial_nodes`, 0x8100a18c; established)

Calls init(null), then for ports 0 and 1: adds a serial controller under the parent (class 5, type 0x13, flags 0, version 1, revision 10, key 0, affinity 1, no configuration data,
identifier `MACE-16550`), stores the port number as that component's key (+0x10), adds a peripheral under it (class 6, type 0x24, flags 0x78 = console in, console out, input, output, version 1, revision 10, no identifier) and
stores the driver entry as the peripheral's driver (+0x30). A failed add asserts (`n16c550Ctlr` line 621, `n16c550Per` line 625).

## Console input ring (0x81017ea0 to 0x810181d8)

One ring per port, 0x40c bytes: +0 flags (1 pass control characters, 2 output held by XOFF, 4 raw), +4 write cursor, +8 read cursor, +0xc 1024 data bytes. Put stores at the write cursor and advances with wrap; the ring is full when the advanced cursor equals the read cursor (1023 usable) and
a dropped byte prints `\ndropped char\n` raw under `VERBOSE`. Get panics (`console getc error`) when empty, then reads a byte anyway. Count is write minus read, plus 1024 when negative.

Receive handler `console_rx_handler(ring, c)` (0x81017f1c; established by emulation, not run in the boot): reads the SPB debug-block word (0xa0001010) and a flag word nothing sets (0x81072d20) first.
1. Raw flag: put and done.
2. XOFF (0x13): set flag 2 unless the ignore-XOFF word (0x81061824) is set; done. Any other character clears flag 2; XON (0x11): done. Else the interrupt check (indirect through 0x81061820): non-zero means consumed.
3. NUL, or flag 1: put and done.
4. Ctrl-D (4): enter interactive mode (the entry stub).
5. Ctrl-A (1) with a debug block and the flag word zero: execute a break (the abort routine) and done.
6. Steps 2 and the check again (SGI's code has the block twice), then put.

The interrupt list (pointer at 0x81061788) defaults to {0x03}; the check (`console_interrupt_char`, 0x81017ea0) raises signal 2 for a listed character, and signal 1 first for ESC. `console_ring_global_init` (0x810180a0) installs the list and, if none, the check.
`private_vector_11_return` (0x810181d0) returns.

## Raw console output (0x810393e0, 0x8103948c)

`puts_raw_console(s)` writes each byte through `putc_raw_console`, a newline as CR then newline. It takes the print lock around the string when the handle word is set (never, in this firmware).
`putc_raw_console(c)` (observed in structure): when `console_is_serial_query` says display, the display driver's write entry gets the byte; otherwise the serial raw transmit. The assert, panic, serial-error and baud-change messages go this way. Not run in the boot.

## Console open and selection (0x81016a90 to 0x81016e3c, 0x81017220, 0x81046494)

`select_console(name)`: `name` null reads `console`; if still unset the table gets `console=g`. With no install record that carries a display driver (the third word of an install record is its display routine), or when the console text starts with `d`,
both ConsoleOut and ConsoleIn are set to `serial(0)`; otherwise ConsoleOut is `video()` and ConsoleIn `keyboard()`. They are written straight into the environment string table (not flash). Observed once at env_init with argument 0.

`open_console` (0x81016b84): closes descriptors 0 and 1; reads ConsoleIn and ConsoleOut; when both exist opens ConsoleIn for read (must give descriptor 0) then ConsoleOut for write (must give 1); success sets the descriptors-open word. Failures print `Cannot open %s for input|output\n` (and, when ConsoleIn's open gives error 13, `Cannot connect to keyboard -- check the cable.\n` first).
The first failure re-runs `select_console(0)`; the second (unless `console` is unset or starts with `d`) sets `NoAutoLoad` to `CONSOLE OPEN FAILED.` and selects the serial port; the third panics `Cannot open any console!`.

`start_all_drivers` bumps a generation word and `start_component_drivers` walks the tree (a component's children before its next sibling): for each component with a driver entry (+0x30) it gets a request, sets operation 0 and the generation, calls the entry with (component, request), marks the component failed (flags bit 0) on a non-zero answer and frees the request. A walk ends when no request can be allocated.
`console_is_display` is true when the display-console record's type byte (+0x58) is 3.

## Signals (0x8100e240 to 0x8100e42c; established)

A table of handler addresses at 0x81060b90 for signals 0 to 18; the pending-bits word sits at the next word (0x81060bdc), where slot 19 would be, so installing a handler for signal 19 would overwrite it (reproduced). `signals_init` fills every slot with the default handler (it enters interactive mode) except slot 1, which gets an
ignore stub, and clears the pending word. `signal_set_handler(sig, h)` (private vector 7): 0 < sig < 20 else returns 7; h = 0 default, 1 ignore, else h; returns the old handler. `signal_raise(sig)`: same range, sets bit sig-1. `signal_next_pending` returns the lowest pending signal number (1-based) or 0; `signal_dispatch(sig)` clears the bit and calls the handler.
`idle_poll` drains pending signals through these.

## Timeout (0x81023e90 to 0x81023f5c)

`timeout_arm(seconds)`: now = GetRelativeTime; the answer is `max(deadline - now, 1)` of a previous timeout if one was armed, else 0; then deadline := now + seconds, armed := seconds. `timeout_check` (every 16th `idle_poll`): when armed and now is not below the deadline (unsigned) it disarms and raises signal 14. `timeout_clear` disarms.

## Power-on message (0x8100df48, 0x810202fc to 0x81020448)

`print_poweron_message_by_console` passes the form by the first letter of `console`: g or G asks for the window form, anything else the text. The text form is `printf("\n\n\n%25s%s\n\n", " ", "Running power-on diagnostics...")`: three blank lines and the text after 24 spaces and the one-space argument (25 columns); two newlines after.
`diag_message_enabled` is false when `diagmode` starts with `v`, else the display test. The window form (display consoles only: when asked for and enabled) builds a window through the gui toolkit and places it three quarters of the way down the screen less half its height; `redraw_poweron_window` redraws it when the console is the display and a window exists. Not run (no display).

## Autoboot check (0x81039ac0)

Reads `AutoLoad` and `NoAutoLoad`. Nothing happens unless AutoLoad starts with y or Y and NoAutoLoad is unset. Then (text menu) the attribute helper, centred mode and hide-cursor run and the prompt text `To perform system maintenance instead, press <Esc>\n` is passed to the start-system routine with a 5-second wait; with the graphical menu the console is switched to graphical mode first and the text is null. A non-zero answer prints a newline, switches the console mode (resume entry = interactive mode), shows the cursor, prints `Unable to boot; press any key to continue:`, waits for a key and prints a newline.
With AutoLoad=No (the captured boot) it returns after the two variable reads (observed). The terminal case of the mode switch is not rebuilt in the stdio module.

## System Maintenance Menu (0x810000e0 to 0x810002fc, 0x810123f0, 0x810422d0 to 0x81042648, 0x810463b0 to 0x81046494)

### Loop

`maintenance_menu_loop` (never returns): ors 0x40 into the restart block, defines the menu, installs `menu_signal_handler` for signal 2, clears lamp bit 0x20, then forever: save a jump context (0x810720e0) and close stale descriptors; clear the `VERBOSE` word when the variable is unset; clear flag 1 of every item and set it on Install and Recover when `diskless` starts with `1`; run the menu; save the context again, close stale descriptors, idle once, set the `VERBOSE` word to 1 when the variable is unset, and run the command monitor (command table 0x81054100, prompt `> `).
`menu_signal_handler` (not run): prints a newline unless the console is a display, sets signal 14 to ignore and jumps to the saved context.

### Data

The menu (0x81058644): item pointer, 1, title `System Maintenance Menu`, prompt `Option?`, empty string, count 6. Items are 16 bytes: name, handler, flags (1 disabled, 2 password, 4 graphical only), button picture. The six, in order, with their flags after define: Start System (0), Install System Software (2), Run Diagnostics (2), Recover System (2), Enter Command Monitor (2), Select Keyboard Layout (4).

### Runner (established)

`run_menu(menu)`: decides text or graphical (`graphical_menu_enabled`: the adapter count is non-zero, `nogui` does not start with y and descriptor 1 answers "display"), sets the graphical word, and switches the console to graphical mode when it is. Then: draw (first time, and after every handler return and every refused or empty choice on the text menu); read a selection; null redraws (text) or just re-reads (graphical); a password item needs the password check to pass; call the handler (the graphical mode is switched to text around it); a non-zero answer leaves the menu.
Text drawing: clear the screen (it prints nothing on a serial console), `\n\n%s\n\n` with the title, then for each item: `%d) %s\n`, a lone `\n` for a disabled item, nothing for a graphical-only one; then the column is reset to 0. Graphical drawing: one button per item stacked 75 pixels apart from a start that centres them (screen height scaled by 2/3 when the aspect word is 0), 50 by 50 pixels, the label 60 right and 15 up of the button.
Selection (text): print `\n%s ` with the prompt, read a line; an empty read leaves with null. The line is read as decimal digits up to NUL or newline with 32-bit wrap-around; a non-digit gives `Please enter a number between 1 and N.` (N = the items before the first graphical-only one). A number outside 1..count, a disabled item, or a graphical-only item also prints `Item %d is not on the menu.\n` first. A valid item is returned. Graphical: a key press (a read byte, or a button's digit) is taken as a one-character line and errors only beep (the crash-hook routine).
`set_console_menu_mode(mode, flags)` stores flags in the low half of the console mode word and either calls the gui toolkit for text (and, for flag 2, sets the display record's type byte to 1) or prints `ESC[35h` and draws the window.

## Called, not rebuilt here

`menu-actions` (the six handlers), `monitor-commands` (the loop and its table), `boot-start-system`, `password`, `gui-toolkit`, `gfx-console-glue` and `gfx-crm-driver` calls are made through the module-map names; the integrator provides them.

## What ran in the stock boot to the prompt (observed)

Executed: both ports' configure and hardware init (twice for both ports, at the tree build and at `start_all_drivers`, then once for port 0 at each of the two console opens), the transmit path, the driver dispatch, the poll-receive and read paths (null reads), console selection, open, the start walk, `signals_init`, the signal-next check, `timeout_clear` and `timeout_check`, ring global init, the power-on text, autoboot with AutoLoad=No, the menu define, the runner, draw and selection up to the prompt.
Not entered: ioctl, read status, baud step-up, the receive handler and every ring put/get, tx_raw, the raw console writers, the break/error paths, `timeout_arm`, signal raise and dispatch, `menu_signal_handler`, `set_console_menu_mode`, the graphical forms.

## Verification of the rebuild

- Host tests in each module: baud divisors and table steps, the ring's cursor wrap and capacity, the interrupt list, flow control, signal numbering and dispatch, timeout arithmetic, the menu number parser, choice rules and the range message, the window placement.
- The rebuilt functions were built (MIPS IV, with the neighbouring modules as empty symbols) and run next to the stock routines in the same emulator, with a fake ARCS layer, environment, UART and tree. Compared per scenario: every device request in order (width, address, value), every call to a neighbour with its arguments, the bytes written to the console, return values and the final state of the owned words.
  Scenarios: 9 baud-variable orderings by 4 console settings by both ports (with and without the environment pointer), hardware init for both ports and five rates, receive matrix (18 status values by 2 verbose settings by 2 ports), transmit with waits and XOFF, open for 5 units by 5 flag values, every ioctl code, read/write/status/poll/init/dispatch over all operations, node building, the receive handler over 4 lists by 2 ignore settings by 8 flag values by 9 characters with and without a debug block, a ring filled past full and wrapped, signals, timeouts, raw writers over the display/open/console variable matrix, console selection, 9 open scripts by 3 console values by 4 variable sets, the start walk with failures and a failed allocation, power-on in 4000 variations, autoboot over the whole variable matrix, text and graphical menu drawing, selection over 16 text and 7 graphical inputs, the runner over password and diskless variants, the loop itself with diskless and VERBOSE variants.
  All matched. The power-on text, the menu and the prompt, built from the rebuilt code on the same stdio, are byte for byte the 217-byte capture.
- **Unverified:** the print-lock path of the raw writer (the lock handle is a constant 0 in the rebuild, so the optimiser removes it), the instruction count and timing of anything, an assert that fires (it ends in the panic code, which the rebuild keeps), the error paths of `build_serial_nodes` after a failed add (the rebuild stops there; the stock goes on to store through a null pointer), a real signal arriving during the menu (the jump uses the existing setjmp/longjmp, which is stubbed here), and any 4.8 difference.

## Strings (verbatim, with run-time addresses)

`Illegal %s value: %s` newline-framed (0x8104a528), `<%d-8N>` (0x8104a578), the three serial error texts (0x8104a584, 0x8104a59c, 0x8104a5b4), `MACE-16550` (0x8104a5cc), `n16c550Ctlr` (0x8104a5d8), `n16c550Per` (0x8104a5f4),
`UNIMPLEMENTED` (0x8104a4a0), `console getc error` (0x8104c95c), `\ndropped char\n` (0x8104c970), `Cannot open %s for %s\n` (0x8104c77c), `ConsoleIn` / `ConsoleOut` (0x8104c794, 0x8104c7a0), `Cannot connect to keyboard -- check the cable.\n` (0x8104c7ac), `input` / `output` (0x8104c7dc, 0x8104c7e4),
`CONSOLE OPEN FAILED.` (0x8104c800), `Cannot open any console!` (0x8104c81c), `Running power-on diagnostics...` (0x8104ae88), `\n\n\n%25s%s\n\n` (0x8104eebc), `To perform system maintenance instead, press <Esc>\n` (0x81052a38), `Unable to boot; press any key to continue:` (0x81052a6c),
`System Maintenance Menu` (0x8104b620), `Option?` (0x8104b638), the item names (0x8104b644 to 0x8104b6a4), `\n\n%s\n\n` (0x81053560), `%d) %s\n` (0x81053568), `\n%s ` (0x81053574), `Item %d is not on the menu.\n` (0x8105357c), `Please enter a number between 1 and %d.\n` (0x8105359c), `ESC[35h` (0x81053948).
