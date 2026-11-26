# USB stacks for NT 4.0, and whether any serves MIPS

Question: does a usable, redistributable USB stack for Windows NT 4.0 on MIPS already exist, so
that the Origin 300's keyboard and mouse need no new one? Searched 2026-11-24.

**Answer: no.** NT 4.0 shipped no USB at all, third-party stacks existed for x86 only, and none
that is available to us is redistributable under shoji's BSD 3-clause licence. We write our own, in Rust.

## What Microsoft shipped

Nothing. NT 4.0 and its service packs carry no USB host-controller or class drivers; Microsoft put
USB in Windows 2000 (WDM, plug and play). Forum threads of the period say so repeatedly
([TechRepublic](https://www.techrepublic.com/forums/discussions/usb-support-in-windows-nt-40/),
[OSR NTDEV, "USB Driver for Windows NT4 needed"](https://community.osr.com/t/usb-driver-for-windows-nt4-needed/6206)).
NT 4.0 has no PnP manager and the HAL owns PCI configuration, so a USB stack on NT 4.0 is a legacy
driver that finds its controller through `HalGetBusData` and does its own hot-plug handling.

## Stacks that existed

| Stack | Maker | Platforms found | Source and licence | Usable for us |
|---|---|---|---|---|
| EdgeUSB, `USBD.SYS` (ships with Edgeport and Rapidport serial adapters) | Inside Out Networks, later Digi | x86 PCs only; the manuals and the Dell Latitude downloads (v2.32, v2.55) name no other CPU; OHCI and UHCI, five hub levels, emulates WDM and PnP | closed binary, vendor licence | no: no MIPS build found, no source, not redistributable |
| NT4 USB stack, WinDK USB extension | BSquare | x86; one vendor post claims "full OHCI and UHCI support"; no other CPU named | commercial, no source | no |
| WinDriver USB | Jungo | x86; toolkit with a host stack and a generic driver; one user reported it worked only on UHCI | commercial toolkit | no |
| [USBNT](https://github.com/ages2001/USBNT) | ages2001 | NT 3.1 to 4.0 on x86 (one `usbnt.sys`), Windows 2000 to XP on x86 and x64; UHCI, OHCI, EHCI, xHCI; hub, HID, mass storage, audio, video; polls by default; creates keyboard and pointer port devices for kbdclass and mouclass | full C source, **GPL-3.0**; portable core behind `usbos.h`, the NT layer and the host-controller code written for little-endian x86 | not as code (see below) |

None of the four names a MIPS, Alpha or PowerPC build. Absence from a search is not proof that
none shipped; it is what the search found. Sources: the pages linked above, the Edgeport and
Rapidport installation guides on [manualslib](https://www.manualslib.com/manual/3665942/Digi-Inside-Out-Networks-Rapidport-4.html),
the Dell driver pages ([R62200](https://www.dell.com/support/home/en-us/drivers/driversdetails?driverid=r62200),
[R69735](https://www.dell.com/support/home/en-us/drivers/driversdetails?driverid=r69735)), and the
USBNT README (the only page of it read; its source was not opened).

### Why USBNT is not a source

- GPL-3.0 against shoji's BSD 3-clause: porting its code or structure into this repository would
  make a derivative we could not license as the repository is licensed. Replan ruling 24 lists
  BSD code as adaptable with attribution and Linux (GPL) as facts only; USBNT is GPL and gets the
  Linux treatment: facts, nothing copied.
- Its NT layer targets x86 (little-endian host, port I/O PCI configuration on NT 3.1, no HAL bus-master
  adapter), so the part that is hard on SGI machines (byte order through the XBridge, DMA addresses
  through `HalGetAdapter`, the interrupt route) is not in it.
- It is C. The owner prefers our own Rust stack unless something usable exists, and nothing does.

One fact it does give independently: an NT 4.0 keyboard and mouse presented to the stock class
drivers need only the port devices `\Device\KeyboardPort0` and `\Device\PointerPort0` and the class
connect, enable and query requests, which is what `ps2port` already implements (README, "creates
keyboard and pointer port devices for kbdclass/mouclass").

## Sources we use instead (ruling 24)

1. Our reverse-engineering repositories: `chips` `devices/lucent_ohci` (registers, identity, reset
   values, graded; commit `08c8955d`). It holds nothing on the IO-8's interrupt wiring or DMA swap
   bits; the open requests are in the [design](../designs/nt4-usb.md#9-what-reverse-engineering-answered-and-what-is-still-open).
2. Specifications, all public: OpenHCI 1.0a (Library, `launcher-docs`
   `library/cache/io-chip/openhci-usb-host-controller-spec-1.0a.pdf`); the Lucent USS-312
   two-port OHCI advance data sheet, rev. 5 (`.../lucent-uss312-two-port-ohci-advance-data-sheet-rev5.pdf`);
   Universal Serial Bus Specification 2.0 for descriptors, standard requests and the hub class;
   Device Class Definition for HID 1.11 and HID Usage Tables 1.12, appendix B for the boot protocol
   (all in the Library under `library/cache/standards/usb/` since 2026-11-25; the
   [design](../designs/nt4-usb.md#10-checked-against-the-specifications) lists them with the page of each fact).
3. OpenBSD and NetBSD `sys/dev/usb` (`ohci.c`, `usb.c`, `uhub.c`, `ukbd.c`, `ums.c`, `hid.c`):
   BSD-licensed, adaptable with attribution. Read for behaviour and timing; the Rust is ours.
4. Linux `ohci-hcd`, `hub.c`, `usbhid`: facts only.
5. QEMU's `lucent-ohci` and `usb-kbd`/`usb-mouse` are the test bench, never a specification. The
   host tests drive a small OHCI and device simulator written from the OpenHCI text (design section 7).
