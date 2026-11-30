# D-0028: Names for the Visual Workstation port, the QLogic and Broadcom chip crates, USB, and the PIC crates and drivers

- Date: 2026-11-24 to 2026-11-26
- Decided by: owner (naming always goes to the owner)
- Status: in force; the designs that still list the proposals are for their owners to update

## Context

Naming goes to the owner. The IP35 design lists proposals, and the USB design names `usbohci.sys` under ruling 2.

## Decision

Owner decisions of 2026-11-26:

- Crates: `pic`, `qlogic-isp` (not `qlisp`) and `bcm570x` (not `bcm5701`).
- Drivers: `ql12160.sys`, `bcm570x.sys` (not `b57nt4.sys`), `ioc4kbd.sys`, `ioc4ser.sys` and `usbohci.sys`.
- Port directory: `vixnt`, the Visual Workstation port (ruling 25).

Amended 2026-11-30 by the owner: the port directory is `visws`. `vixnt` stays the name of the project only; no file, crate, image, directory, symbol or profile carries it. The loader image is `arcldrxp.exe` and its crate `visws-loader`.

`usbohci.sys` was named on 2026-11-25: the host controller, core, hub and HID boot class in one image, with `usbstor.sys` later.

## Alternatives rejected

Applying a name before the owner gives it. The proposals `qlisp`, `bcm5701` and `b57nt4.sys` are not used.

## Consequences

The IP35 design (section 13) still lists the superseded proposals until its owner updates it. Code uses the names that exist (`crates/ohci`, `drivers/usbohci`).

## Links

- [nt4-usb section 2](../designs/nt4-usb.md)
- [ip35 design section 13](../designs/ip35-nt-platform.md)
- [replan ruling 25](../plans/replan.md)
