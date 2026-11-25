# ioc3kbd

`ioc3kbd.sys`, a keyboard and mouse port driver for the IOC3's PS/2 block, in place of `i8042prt.sys`. The port logic is
the shared [`ps2port`](../ps2port) core; this crate finds the IOC3 on the Bridge and supplies its register access. The
register map is `ioc3::ps2` in [`crates/ioc3`](../../crates/ioc3), host-tested.

Serves the Origin 200 and Origin 2000 (IP27). The Origin 2000 checks use the IO6G BaseIO, which project decision 8 picks for
input (the notebook's Origin 2000 runs are on it).

Design: the driver scans buses 0 and 1 for the IOC3 (PCI vendor `10a9`, device `0003`) through `HalGetBusData`, maps its
BAR0 through `HalTranslateBusAddress` on the bus it was found on (address space 1 means the HAL's pointer is already
usable), and clamps each port's clock after three characters. It polls both receive paths from a 15 ms timer; no
interrupt is enabled. At start it resets both devices and prints the replies.

The Origin 300 puts its IOC3 on bus 1, but its IO-8 board has no PS/2 ports, so the driver finds the chip and nothing
answers: the reset replies are `00000000`, not the Origin 200's `00aafa02` (the notebook's 2026-11-24 entry, observed on
the model). Keyboard input on that machine needs a USB host-controller driver, which is not started.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/ioc3kbd/build.sh
```

Run: `tools/bootcheck/boot origin200-desktop`, and likewise `origin200-mp-desktop`, `origin2000-desktop` and
`origin2000-mp2-desktop`. Each check waits for `ioc3kbd: ready` and the two reset-reply lines.

Sources: the IOC3 register layout in the chips reverse-engineering repository's IOC3 page (software expectation, per
the Origin design's section 5.2; the commit is not pinned here); Linux's `ioc3` driver for the PS/2 block. The QEMU model
is the test bench, not a source.

Unsure: the PS/2 block on a real IOC3 has not been driven; the Origin 2000 keyboard path is the model's wiring of the IO6G,
not a board that was seen.

See [the Origin design, 5.2](../../docs/designs/origint-nt-platform.md#5-2-ioc3-keyboard-and-mouse-new) and the
[Origin notebook](../../docs/notebooks/origint.md) (2026-11-24).
