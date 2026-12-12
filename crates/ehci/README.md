# ehci

An EHCI USB 2.0 host controller behind the `usb` core's `HostController` trait, for the NEC uPD720101's EHCI function
(`1033:00e0`, class `0c0320`; `chips` `devices/upd720101`), plus `release_ports`, the older hand-off that only clears
CONFIGFLAG. `Ehci` runs the controller for high speed devices and gives every full and low speed device to a companion
OpenHCI controller, so `usbohci.sys` still owns those. A keyboard behind a high speed hub is reached through the hub's
transaction translator with split transactions.

**What it does.** `take_from_bios` does the legacy support hand-off through PCI configuration space (OS semaphore, up to a
second's wait, forced clear). `init` halts, resets, points the controller at a 1024-entry periodic list and the async
list head, runs it with both schedules on and sets CONFIGFLAG last. Interrupts stay off: the controller is polled. A root
port reset signals 50 ms and ends within 2 ms; a port that is not enabled after it, or whose line is K before it, is
released with the port-owner bit and reads as empty here. Control transfers use one queue head linked into the async
list for the transfer and taken out with the async advance doorbell. Interrupt IN pipes (four) are queue heads behind a
sentinel in the periodic list, polled in microframe 0 of every frame (split ones complete in microframes 2 to 4), each
with a ring of four qTDs whose last is an idle dummy, as Linux's `qh_append_tds` keeps its queue. `poll_interrupt`
retires one transfer per call, clears a halt, and re-points the overlay when a controller took the idle dummy into it.
The 11-bit frame number is extended to the 16 bits the class drivers time key repeat by.

**Not done.** Bulk and isochronous transfers, interrupt delivery, a polling interval longer than a frame, the
transaction translator buffer clear after a failed split control transfer, hub per-port translators, port suspend and
test modes, 64-bit buffer addresses (the segment is written 0 and the pool must be below 4 GiB).

**Inferred.** The NEC part's BAR is 256 bytes, HCCPARAMS reads `0x0000e806` (extended capabilities at config `0xe8`, the
legacy support capability), CONFIGFLAG resets to 0 and the EHCI function uses INTC (QEMU's `nec-usb-hcd` manual page).

**Unknown.** Whether the stock SGI PROM sets CONFIGFLAG or holds the controller through the legacy support capability;
the NEC part's EHCI revision (0.95 or 1.0); short-packet handling when a qTD's alternate pointer is terminate (the rings
and the control data stage always name an alternate). Not run on hardware or in a guest.

**Sources.** Registers and descriptors are EHCI 0.95 as Linux's `include/linux/usb/ehci_def.h` and
`drivers/usb/host/ehci.h` have them, and the schedule, reset and hand-off behaviour is `ehci-hcd.c`, `ehci-hub.c`, `ehci-q.c`,
`ehci-sched.c` and `pci-quirks.c` (all software expectation: the EHCI specification is not in the Library). The NEC
part's structure (two companions, EHCI sees every port, ids and class codes) is the `chips` page, e6d0131f. The
transaction translator fields are USB 2.0 section 11.14 through `usb`.

**Build and test.** The host tests run a software controller (`src/sim.rs`) over `usb::sim`'s topology and put the
class driver on top. They need the crate in the root workspace.

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p ehci
```
