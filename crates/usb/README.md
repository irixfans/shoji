# usb

The USB core for the NT 4.0 drivers: setup packets and descriptor parsing, the `HostController` trait a controller crate
implements, and `Bus`, which debounces and resets each root port, gives the device an address, reads its descriptors,
configures it and walks external hubs (five tiers, sixteen devices). Blocking and polled; it runs at PASSIVE_LEVEL in a
driver's start-up. Class crates (`usbhid`) read `Bus::devices()` and open pipes through the same trait.

**Hardware.** None: it is the protocol layer. It serves the Origin 300's IO-8 (Lucent OpenHCI 11c1:5802) through
`ohci`, and any controller that implements the trait (`ehci` for high speed, UHCI later).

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

**Hot-plug.** `rescan_root` looks at the root ports whose connection-change bit is set: what left is detached (with every
device behind a hub that left), what is there now is debounced, reset and attached. `rescan_hubs` reads each hub's port
status through the hub requests and does the same for a port whose change bit is set, so no hub interrupt pipe is needed.
Both return a `Rescan` of address masks (bit `addr - 1`); an address in `removed` and `added` was reused. `root_changed` is
the cheap register look a poll uses to decide whether to rescan. A rescan blocks for descriptor reads and port resets, so a
driver runs it from a work item, not a deferred routine.

**Speed and translators.** `Speed::High` is what an EHCI root port or a high speed hub's port (`wPortStatus` bit 10) reports. A
full or low speed device behind a high speed hub carries a `Target::tt` naming that hub and the port the device, or the full
speed hub leading to it, hangs from; a device on a root port, or one that is itself high speed, has none (USB 2.0 section 11.14).
A high speed endpoint 0 is addressed with 64-byte packets from the first transfer (section 5.5.3). The hub's per-port
translator count is not read: every port is taken to use the hub's one translator.

**Unsure.** Low-speed devices behind a full-speed hub are addressed with the
speed the hub reports but the preamble handling is the controller's. Not run on hardware.

**Design.** [nt4-usb.md](../../docs/designs/nt4-usb.md), [stacks research](../../docs/research/nt4-usb-stacks.md).
