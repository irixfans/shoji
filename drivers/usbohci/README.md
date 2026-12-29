# usbohci

`usbohci.sys`: finds every OpenHCI function by its PCI class (0c0310) on bus 0 or 1, reading functions 1 to 7 of a device whose
header type says it is multi-function (slot number = device | function << 5), up to four. For each it turns on memory decode and
bus mastering, maps BAR0, takes one page of common buffer from `HalGetAdapter` and `HalAllocateCommonBuffer`, hands the
controller to `crates/ohci`, walks its bus with `crates/usb` and binds the boot keyboards and mice with `crates/usbhid`.
Each controller has its own bus and HID state. A function of class 0c0320 (EHCI) is handled first by `crates/ehci`, which
clears its CONFIGFLAG so the OpenHCI companions own the ports. `usbehci.sys` (`drivers/usbehci`) drives the EHCI function for high speed devices and must start after this driver; without it a high speed device stays unreachable.
`ps2port` supplies the port devices (`\Device\KeyboardPort<m>` and `\Device\PointerPort<m>`, the first free `m`), the
device-map entries naming the service `usbohci`, the class driver requests and the 15 ms timer that carries the events to
`kbdclass.sys` and `mouclass.sys`. A shutdown notification puts the controller in USBRESET so it stops writing the frame
number into memory.

**Installation today.** `tools/bootcheck/boot` copies the image over `i8042prt.sys` on the test disk (`KBD_SYS`), as it
does `ioc3kbd.sys`, so the service there is still `i8042prt` and the device map names a `usbohci` service key that the disk
does not have. Installing it as its own `usbohci` service is the OEM driver install rework's job (not done yet).

**EHCI hand-off.** NEC's uPD720101 is two OpenHCI functions and one EHCI function (`chips` `devices/upd720101`: ids 1033:0035 and
1033:00e0, INTA, INTB and INTC, EHCI sees every port and the OpenHCI cores take ports 1, 3, 5 and 2, 4). While an EHCI's CONFIGFLAG
is set it owns the ports (EHCI 0.95 as `include/linux/usb/ehci_def.h`: software expectation, the specification is not in the
Library). Whether the stock PROM sets the flag is unknown, so the driver clears it when set, stopping a running controller first,
and leaves a clear flag alone. The register window is read from CAPLENGTH.

**Hardware.** The Origin 300 IO-8's Lucent OpenHCI (11c1:5802, head F device 5, PCI bus 1 for NT). Whether it serves the
Fuel and the Tezro is not known. The NT ARC stage (`devarc/src/ip35.rs`) gives the controller its BAR0, enables
memory and bus mastering as a PROM would, and sets the XBridge's PCI retry hold to 4 for a Lucent part, as IRIX's bridge attach does.

**Sources.** The OpenHCI, USB and HID specifications through the crates it uses; NT 4.0's DDK structures for the port
and DMA calls (`DEVICE_DESCRIPTION`); `ps2port` for the class driver protocol.

**Build and test.**

```sh
NT_KITS=/path/to/mirror tools/build -w WORK drivers     # builds and checks usbohci.sys with the others
NT_KITS=/path/to/mirror QEMU=... tools/bootcheck/boot origin300-usb    # types the logon, clicks and opens System Properties and winmsd over USB
```

**Interrupt.** The controller's Interrupt Line byte (configuration dword 0x3c) is the level and vector for
`HalGetInterruptVector`, which `ps2port` connects as a shared level interrupt. The interrupt routine claims it when
`HcInterruptEnable` and `HcInterruptStatus` agree on WDH, clears only the master enable and queues the deferred routine;
that routine acknowledges WDH, reads the pipes and unmasks. Only WDH is enabled: no root hub status change, so hot-plug
is found by the timer. A line of 0 or 0xff, no vector or a failed connect leaves the port on the 15 ms timer, which
runs as the repeat clock and the net for a lost interrupt either way.

**PCI-X.** A PIC head in PCI-X mode has no 32-bit direct DMA window and OpenHCI takes 32-bit pointers (`chips` `devices/pic/facts-outside-census.md`, established for IRIX, software expectation for the window). The mode is widget status bit 33, which the HAL sees and a driver does not, so the driver refuses any OpenHCI function that lists a PCI-X capability (id 7) in its capability list, says how many, and binds the rest. Unknown: whether any OpenHCI part carries the capability on a conventional head, which this would refuse too.

**Several controllers.** Only the first started controller's Interrupt Line is connected; a controller on another line is not
unmasked and is read by the 15 ms timer (a second line would need a second connect in `ps2port`, unknown whether the Onyx 350 uses
INTA and INTB separately). Where the card sits (head, device) and which port holds the keyboard are unknown, so every function
is scanned and every controller's bus is bound.

**Repeat and LEDs.** A USB keyboard does not repeat a held key, so `usbhid` does: the newest key pressed (not a modifier)
repeats after the delay the class driver set (default 250 ms) at its rate (default 30 per second), at most once per poll,
timed by the controller's frame counter. The lock LEDs go to each keyboard as a HID SET_REPORT output report (Num Lock bit 0, Caps
Lock bit 1, Scroll Lock bit 2, as Linux's `usbkbd.c`), sent by the work item because the transfer blocks, once per change and again
for a keyboard that binds later. A keyboard that STALLs the report is not asked again; one that does not answer or garbles it is asked up to three times. Software expectation: the HID specification is not in the Library.

**Hot-plug.** The poll reads each root port's connection-change bit (no root hub interrupt is enabled: the poll runs every 15 ms for the keyboards' reports anyway, so the check is a few register reads and an interrupt would save none of it) and, every second by the controller's frame counter (not by poll count, which interrupts raise), asks
the hubs on the bus. Either marks the controller and queues one system work item, because a rescan blocks for descriptor
reads and port resets. While a controller is marked the poll only acknowledges its done queue; the work item runs `Hid::rescan`, then clears
the mark. A removed keyboard's held keys are released on the next poll. A bus holds 16 devices and a controller 4 HID interfaces.

**Unload.** `DriverUnload` is set. The I/O manager calls it only once no file object is open on either port device, and `kbdclass.sys` and `mouclass.sys` hold one each while they run, so in practice it never runs under a logged-on NT (a software expectation from the DDK's unload pending flag; no check unloads a driver, so not run). If it runs it cancels the
timer, removes the deferred routine and waits for one in flight, waits for the work item, stops each controller under the
interrupt lock, disconnects the interrupt, frees the common buffers and unmaps BAR0, then deletes the device-map values, the
shutdown notification and both port devices. The other keyboard drivers do not unload.

**Unsure.** Nothing sets the line on the Origin 300's head F yet (the HAL or ARC stage must write it, open), so the driver
polls there; delivery was shown on a Fuel only. Key repeat and the lock LEDs are `usbhid`'s and the wheel byte reaches the mouse class driver as `MOUSE_WHEEL` (host-tested; the class driver's reading of it is a software expectation). The bus and HID rescans have host tests; the work item, the unload and their kernel calls have never run in a guest. Run on QEMU's model only.

**Design.** [nt4-usb.md](../../docs/designs/nt4-usb.md); notebook [ip35](../../docs/notebooks/ip35.md).
