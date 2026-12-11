# ioc4kbd

`ioc4kbd.sys`, a keyboard and mouse port driver for the IOC4's PS/2 block. Setup installs it under its own file and service name: the stage's `SGI-IOC4-KEYB` and `SGI-IOC4M` nodes map to it, and Microsoft's `i8042prt.sys` stays untouched. The port logic is the shared [`ps2port`](../ps2port) core; this crate finds the IOC4 and supplies its register access. The registers are `ioc4::ps2` in [`crates/ioc4`](../../crates/ioc4), host-tested.

Serves the Origin 350 (and, by the same IO9, the Onyx 350 and Tezro) in NT's bus numbering: the IOC4 is configuration device 1 of PIC head 0, PCI bus 0. IOC4 chip revision `0x53` in the published Origin 350 captures. Nothing here has run on a machine.

Design: scans PCI buses 0 and 1 for the first IOC4 (`10a9:100a`) through `HalGetBusData`, maps its BAR0 through `HalTranslateBusAddress`, writes the control word (clock clamp after three characters, the value IRIX stores) and polls both receive paths from the core's 15 ms timer. No interrupt is enabled, so the IOC4's other-interrupt word (keyboard bit 6) is left alone. The words are 32-bit at their plain offsets `0x200` to `0x210`: the byte lane of the UART and byte-bus blocks does not apply. Whoever sets the card up must give it BAR0 and a device window before NT starts: the NT ARC stage does for the IOC4 it prints on, and the HAL keeps that mapping.

Controller port 0 is the keyboard and port 1 the mouse, as the core's reset sequence and QEMU's IOC4 have them. Which port reaches which connector on a real IO9 is unknown (the product guides do not say).

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/ioc4kbd/build.sh
```

Run: `tools/bootcheck/boot origin350-prom-desktop`. The check waits for `ioc4kbd: ready` and the two reset-reply lines.

Sources: the chips reverse-engineering repository's IOC4 pages (`devices/ioc4`, commit `5577ffe4`: register offsets established as code, bit names from OpenBSD's `iockbcreg.h`); OpenBSD's `iof.c` and `iockbc.c` for the structure, reused from the `ioc3kbd` driver. QEMU's IOC4 is the test bench, not a source; it attaches a keyboard and mouse whatever the board.

Unsure: the PS/2 block on a real IOC4 has not been driven; the transmit-pending wait (control bits 0 and 1) is the core's fixed delay rather than a poll of them; the keyboard reset wait is not tuned to real keyboards.

See [the Origin 350 design, 5.2](../../docs/designs/ip35-nt-platform.md#5-2-keyboard-and-mouse) and the [ip35 notebook](../../docs/notebooks/ip35.md).
