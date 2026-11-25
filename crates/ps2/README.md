# ps2

PS/2 keyboard scan-code translation: set 2 bytes from the keyboard to set 1 make and break codes,
which NT's keyboard class expects. `Translator::feed` takes one byte and returns up to six set 1
bytes. It keeps state for the `E0` extended prefix, the `F0` break prefix and the eight-byte `E1`
Pause sequence. Protocol bytes (ack, self-test pass, resend) and unknown codes produce nothing.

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
with no break, protocol bytes, recovery after a bad Pause sequence, and distinct set 1 codes.

Design: [windo2 design](../../docs/designs/windo2-nt-platform.md) for the MACE keyboard.
