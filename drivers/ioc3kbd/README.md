# ioc3kbd

`ioc3kbd.sys`, a keyboard and mouse port driver for the IOC3's PS/2 block. Setup installs it under its own file and service name: the stage's `SGI-IOC3-KEYB` and `SGI-IOC3M` nodes map to it, and Microsoft's `i8042prt.sys` stays untouched. The port logic is
the shared [`ps2port`](../ps2port) core; this crate finds the IOC3 on the Bridge and supplies its register access. The
register map is `ioc3::ps2` in [`crates/ioc3`](../../crates/ioc3), host-tested.

Serves the Origin 200 and Origin 2000 (IP27). The Origin 300 (IP35) uses USB instead; its checks no longer fit a Cad Duo (SGI part
030-1155-, an IOC3 card with PS/2 ports) except `origin300-dualnet`. The Origin 2000 checks use the IO6G BaseIO, which owner
ruling 8 picks for input (the notebook's Origin 2000 runs are on it); a Cad Duo is its acceptable alternative. IOC3 chip
revision not recorded.

Design: the driver scans buses 0 and 1 for IOC3s (PCI vendor `10a9`, device `0003`) through `HalGetBusData`, maps the BAR0 of
each through `HalTranslateBusAddress` on the bus it was found on (address space 1 means the HAL's pointer is already
usable), resets its keyboard port and keeps the first chip whose port answers (else the first found), and clamps each port's
clock after three characters. Whoever sets the card up must give it BAR0 and a device window before NT starts: the NT ARC
stage does this for an IOC3 card in head E (`devarc/src/ip35.rs`), as a PROM would. It polls both receive paths from a 15 ms timer; no
interrupt is enabled. At start it resets both devices and prints the replies.

The keyboard's lock LEDs and typematic go through `ps2port`'s `HOST_COMMANDS`: the class driver's settings are sent as 0xed and 0xf3
with their argument byte, and the keyboard's 0xfa, 0xfe or 0xff is taken off the receive stream. Each byte goes out as IRIX's
`pckm_sendok` and `pckm_pollcmd` send one: the port's control bit (bit 0 keyboard, 1 mouse) is read up to 250 times 50 us apart until it is
clear, then the transmit register is written. A bit still set after that sends nothing (IRIX writes anyway; what the chip does with a
write then is unknown), and the command's own resends cover the lost byte. The mouse is not asked for its wheel (`MOUSE_WHEEL` false):
with it asked, the model's pointer moved once and then stopped, and no source covers four-byte packets through the IOC3's receive
slots.

The checks read what QEMU's PS/2 keyboard was given (`ps2_set_ledstate` and `ps2_write_keyboard` traces). The `[keys]` table of
`origin200-prom-desktop` and `octane-desktop` toggles Caps Lock twice at the desktop, and the keyboard must be given LED state 4 and then 0.
NT sets the typematic rate itself at start-up (0xf3 and 0x20: 30 a second, 500 ms), so the same traces must show that pair after the enable.

The Origin 300 puts its IOC3 on bus 1, but its IO-8 board has no PS/2 ports: alone, the driver finds that chip and nothing
answers (reset replies `00000000`, not the Origin 200's `00aafa02`; the notebook's 2026-11-24 entry, observed on the model).
The board has an OpenHCI controller, so the driver then declines to load: NT reads only the first keyboard port, which belongs
to `usbohci.sys` there. Text mode loads both from the family CD.
With a Cad Duo in head E (PCI bus 0) the driver passes over the IO-8's chip and takes the card's, and the replies are
`00aafa02`.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/ioc3kbd/build.sh
```

Run: `tools/bootcheck/boot origin200-desktop`, and likewise `origin200-mp-desktop`, `origin2000-desktop`,
`origin2000-mp2-desktop` and `origin300-dualnet` (a Cad Duo in head E device 2). Each check waits for `ioc3kbd: ready` and the two reset-reply lines.

Sources: the IOC3 register layout in the chips reverse-engineering repository's IOC3 page (software expectation, per
the Origin design's section 5.2; the commit is not pinned here); Linux's `ioc3` driver for the PS/2 block. The QEMU model
is the test bench, not a source.

Unsure: the control bits 0 and 1 are a transmit-busy flag only by the name `pckm_sendok` (inferred); the PS/2 block on a real IOC3 has not been driven; the Origin 2000 keyboard path is the model's wiring of the IO6G,
not a board that was seen; a Cad Duo in an Origin 300 riser slot is the model's wiring too (its interrupt is INTB by
inference, and the driver polls); the probe's 100 ms wait is not tuned to real keyboard reset times.

See [the Origin design, 5.2](../../docs/designs/origint-nt-platform.md#5-2-ioc3-keyboard-and-mouse-new) and the
[Origin notebook](../../docs/notebooks/origint.md) (2026-11-24).
