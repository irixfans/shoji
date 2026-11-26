# usb

The USB core for the NT 4.0 drivers: setup packets and descriptor parsing, the `HostController` trait a controller crate
implements, and `Bus`, which debounces and resets each root port, gives the device an address, reads its descriptors,
configures it and walks external hubs (five tiers, eight devices). Blocking and polled; it runs at PASSIVE_LEVEL in a
driver's start-up. Class crates (`usbhid`) read `Bus::devices()` and open pipes through the same trait.

**Hardware.** None: it is the protocol layer. It serves the Origin 300's IO-8 (Lucent OpenHCI 11c1:5802) through
`ohci`, and any controller that implements the trait (EHCI and UHCI later).

**Sources.** Universal Serial Bus Specification 2.0 chapters 4, 5, 7, 9 and 11 and HID 1.11 for the class requests, both
in the Library (`launcher-docs` `library/cache/standards/usb/usb_20.pdf`, sha256 `d39698a3...`, and `hid1_11.pdf`). Every
descriptor offset, request code, timing and hub bit the crate uses was checked against the text, with the page, in the
[design](../../docs/designs/nt4-usb.md#10-checked-against-the-specifications). OpenBSD's `usb.c` and `uhub.c` are the BSD
cross-check for timings. No code is copied.

**Build and test.** The `sim` feature (and the crate's own tests) provide `usb::sim`, a simulated topology of a root hub,
boot keyboard, boot mouse and hubs that `ohci`'s tests reuse.

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p usb
```

Run it after `tools/build image`, in a new empty directory for `WORK`.

**Power-up order.** `scan_root` powers every root port off, waits 10 ms, then powers them on one at a time, as IRIX does
(a software expectation, from the `chips` page `platforms/ip35/usb-ohci.md`).

**Unsure.** Hot-plug is not handled (the walk runs once); low-speed devices behind a full-speed hub are addressed with the
speed the hub reports but the preamble handling is the controller's. Not run on hardware.

**Design.** [nt4-usb.md](../../docs/designs/nt4-usb.md), [stacks research](../../docs/research/nt4-usb-stacks.md).
