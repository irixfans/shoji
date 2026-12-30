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

**Established.** For the NEC part, from the uPD720101 user's manual S16336EJ4V0UM (`chips` `devices/upd720101/README.md`, `66ca2252`): the BAR is 256 bytes and CAPLENGTH 0x20, HCCPARAMS is `0x0000e806` (the legacy support capability at config `0xe8`), USBLEGSUP resets to `0x00000001` (the BIOS-owned semaphore clear) and CONFIGFLAG resets to 0 (pp. 48 to 52, 76 to 84). The EHCI function uses INTC.

**Legacy support on the NEC part.** `take_from_bios` follows Linux's `ehci_bios_handoff` (`pci-quirks.c`, `db2ddb87`): the OS semaphore is set only when the BIOS one is, the BIOS one is cleared by force after a second, USBLEGCTLSTS is always zeroed, and CONFIGFLAG is cleared only when the firmware held the controller. On this part the path is the "not held" one: USBLEGSUP resets with the BIOS bit clear, and the IP35 PROM's USB stack is OHCI-only (strings of the I/O PROM image, `chips` `devices/upd720101`, inferred), so it never takes the EHCI. The one difference from Linux is the write width: Linux writes the semaphore bytes alone, while NT 4.0's `HalSetBusData` writes from offset 0, so a dword is changed by read-modify-write and a BIOS that cleared its bit between the read and the write would have it set again. That cannot happen here with the bit clear. Host test `the_necs_hccparams_name_the_legacy_capability_at_e8_and_a_clear_configure_flag_stays_clear`.

**Unknown.** Whether the stock SGI PROM sets CONFIGFLAG or holds the controller through the legacy support capability (the strings say no; no code was read);
the NEC part's EHCI revision (0.95 or 1.0). Not run on hardware; in a guest, on QEMU's Onyx 350 only (`onyx350-usb`).

**Sources.** Intel's EHCI 1.0 specification (Library, `datasheets/intel-ehci-specification-1.0.pdf`): every register, descriptor
and rule the crate relies on was read against it, with the page, in the
[design](../../docs/designs/nt4-usb.md#the-ehci-side). The code was first written from Linux's `include/linux/usb/ehci_def.h` and
`drivers/usb/host/ehci.h` have them, and the schedule, reset and hand-off behaviour is `ehci-hcd.c`, `ehci-hub.c`, `ehci-q.c`,
`ehci-sched.c` and `pci-quirks.c` (software expectation where the specification is silent). The NEC
part's structure (two companions, EHCI sees every port, ids and class codes) is the `chips` page, e6d0131f. The
transaction translator fields are USB 2.0 section 11.14 through `usb`.

**Build and test.** The host tests run a software controller (`src/sim.rs`) over `usb::sim`'s topology and put the
class driver on top. They need the crate in the root workspace.

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p ehci
```
