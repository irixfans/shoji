# pic

The PIC, the XIO to PCI-X bridge of the Origin 350, Onyx 350 and Tezro: one crossbar widget with two PCI heads. The crate
holds the register map, the identity check, the head bring-up a little-endian CPU needs, configuration cycles, the four device windows, interrupt
routing and the 32-bit direct DMA window, all over `mmio::Io` so the host tests drive a chip written from the register
description.

**Hardware.** PIC parts `0xd102` and `0xd112`, revisions 1 to 3 (revision 3 in the one published Origin 350 log), at widget 15,
and widget 11 as well on a Tezro's two- and four-processor board. Registers are 64-bit and only `ld`/`sd` reach them (SGI's erratum
for half-stores); head 1's start `0x80_0000` into the widget. Internal slot *n* is configuration device *n* + 1.

**Unsure.**
- Little-endian system mode is rule R of the [IP35 design](../../docs/designs/ip35-nt-platform.md#2-3-pic), an approximation:
  with Control bit 9 clear a processor `ld` returns the numeric doubleword. `LE_NUMERIC` is the one line that flips it. No
  specification is held; a read on silicon would settle it. The sense of bit 9 itself is inferred (the stock IP35 PROM sets it, the SN2 PROM clears it).
- `bring_up` finds a head in either byte order (the chip leaves reset big-endian) and writes the big-endian view with the
  doubleword byte-reversed until bit 9 is clear. That reversal is the byte-lane arithmetic of a little-endian CPU on a big-endian
  bus, inferred, as the XBridge hand-off is.
- The pin to slot map in the interrupt-device word and the falling-edge clear packets (`INT_MODE` all ones) follow OpenBSD; IRIX
  writes `0x6db6db` and mode 0 at attach. Whether the enable bit gates a forced packet is unknown.
- The per-head widget destination (`+0x38` bits 51:48) follows IRIX; the PROM's self-test writes a Bridge-style pair instead.
- Reset values are unknown; the code writes what it relies on. So `window::Windows` starts with all four windows free and
  never reads a Device(n) base as a claim; it keeps the other Device bits as found.
- The windows use the XBridge's layout with four of them (two of 2 MiB, two of 1 MiB; a 2 MiB window's base is rounded to an even
  megabyte, like the XBridge's reset bases: an assumption). That layout is a software expectation from IRIX, OpenBSD and Linux headers; the PROM's own
  use of the base field (window index and widget number) is different and is not copied.
- QEMU's `origin350` models rule R only with commit `533beeb4c28` (design P1 to P4); without it `bring_up` stops at its Control read-back. The model
  and the crate share the inference, so a pass is agreement, not evidence. Never run on hardware.

**Sources.** The chips repository's `devices/pic` page at `08c8955d` (identity, attach sequence, the SN2 PROM's set-up, interrupt
packets, the force registers); OpenBSD `sys/arch/sgi/xbow/xbridge.c` at `2df91d80c104` (ISC licence: the pin routing, the
INTA/INTB pin rule, the end-of-dispatch force and the 64-bit register access are adapted from it). QEMU's `sgi-pic` is a test
bench, not a source.

**Build and test.**

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p pic
```

**Consumers.** `bridge::pci` (configuration, the windows and the pin rule, through `Slots.head` and `Windows::pic`) and the IP35 HAL's phase 0 on a PIC board (`Head::check`, `route_pins`, `set_enable`, the direct map; host tests only). The NT ARC stage's `pic` build (`devarc/src/ip53.rs`) calls `bring_up` on both heads and uses the windows for the IOC4 and the ISP12160; it ran on QEMU's `origin350` with commit `533beeb4c28`.
**Design.** [ip35-nt-platform.md](../../docs/designs/ip35-nt-platform.md) sections 2.3, 3.3, 4.4, 4.6 and 4.9;
[ip35-family.md](../../docs/designs/ip35-family.md) section 4.
