# usbohci

`usbohci.sys`: finds an OpenHCI controller by its PCI class (0c0310) on bus 0 or 1, turns on memory decode and bus
mastering, maps BAR0, takes one page of common buffer from `HalGetAdapter` and `HalAllocateCommonBuffer`, hands the
controller to `crates/ohci`, walks the bus with `crates/usb` and binds the boot keyboards and mice with `crates/usbhid`.
`ps2port` supplies the port devices (`\Device\KeyboardPort<m>` and `\Device\PointerPort<m>`, the first free `m`), the
device-map entries naming the service `usbohci`, the class driver requests and the 15 ms timer that carries the events to
`kbdclass.sys` and `mouclass.sys`. A shutdown notification puts the controller in USBRESET so it stops writing the frame
number into memory.

**Installation today.** `tools/bootcheck/boot` copies the image over `i8042prt.sys` on the test disk (`KBD_SYS`), as it
does `ioc3kbd.sys`, so the service there is still `i8042prt` and the device map names a `usbohci` service key that the disk
does not have. Installing it as its own `usbohci` service is the OEM driver install rework's job (not done yet).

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

**Unsure.** Polled only: the controller's interrupt is not routed (design 5). No hot-plug after start-up, no key repeat,
no LEDs. Unload is not supported. Run on QEMU's model only.

**Design.** [nt4-usb.md](../../docs/designs/nt4-usb.md); notebook [ip35](../../docs/notebooks/ip35.md).
