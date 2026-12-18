# ps2

PS/2 keyboard scan-code translation: set 2 bytes from the keyboard to set 1 make and break codes,
which NT's keyboard class expects. `Translator::feed` takes one byte and returns up to six set 1
bytes. It keeps state for the `E0` extended prefix, the `F0` break prefix and the eight-byte `E1`
Pause sequence. Protocol bytes (ack, self-test pass, resend) and unknown codes produce nothing.

`cmd` is the host's side of the keyboard protocol: the LED and typematic commands, the acknowledge and resend handling, and the typematic byte for a rate and delay.

`mouse` decodes the mouse's three-byte packets and, in wheel mode, the four-byte ones of Microsoft's IntelliMouse protocol (the wheel is a signed
four-bit count in the fourth byte's low bits), and holds the command sequence that asks a mouse for the wheel: sample rates 200, 100 and 80, then
Get Device ID, which a wheel mouse answers with 3. Linux's `psmouse` is the source; a software expectation, not read from a mouse of ours.

## Hardware

Keyboards on the PS/2 blocks that do no translation themselves: the IOC3 PS/2 ports (Origin boards)
and the MACE PS/2 ports (O2). The Indy's 8042 translates in hardware, so the stock `i8042prt` driver
does not need this crate.

The `ps2port` core uses it for the `ioc3kbd` and `macekbd` drivers.

## Sources

The code does not name the document its tables came from. Unsure: which reference the set 2 to set 1
pairing was checked against. The keyboard path was run under QEMU, with `sendkey` input, in the
[origint notebook](../../docs/notebooks/origint.md).

## Build and test

`tools/build host-tests`. The tests cover letters on make and break, the number row and function keys,
extended keys keeping their prefix, modifiers against their extended twins, Pause as a fixed sequence
with no break, protocol bytes, recovery after a bad Pause sequence, and distinct set 1 codes; the command state machine's acknowledge, resend
and timeout paths; and the mouse parser's sign extension, resynchronisation, wheel byte and the wheel handshake.

`o2-input` runs the LED, typematic and wheel exchanges in a guest and reads them from QEMU's PS/2 trace (the model's, not a keyboard's).

Design: [windo2 design](../../docs/designs/windo2-nt-platform.md) for the MACE keyboard.
