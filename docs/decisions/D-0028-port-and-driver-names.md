# D-0028: Names for the Visual Workstation port, the QLogic and Broadcom chip crates, USB, and the PIC crates and drivers

- Date: 2026-11-24 and 2026-11-25 (vixnt, usbohci.sys); later names per the maintainer's brief
- Decided by: owner (naming always goes to the owner)
- Status: partly recorded in the designs; see the inconsistency list in the program plan

## Context

Naming goes to the owner. The IP35 design lists proposals and the USB design names `usbohci.sys` under ruling 2.

## Decision

`vixnt` is the Visual Workstation port directory (ruling 25). `usbohci.sys` is the USB host controller, core, hub and HID boot class in one image, with `usbstor.sys` later. The brief names `qlogic-isp` and `bcm570x` for the QLogic and Broadcom parts and a set of names for the PIC crates and drivers; the IP35 design still lists the proposals `qlisp`, `bcm5701`, `pic`, `ql12160.sys`, `b57nt4.sys`, `ioc4kbd.sys` and `ioc4ser.sys`.

## Alternatives rejected

Applying a name before the owner gives it.

## Consequences

Until the designs are updated, the two sets of names disagree. Code uses the names that exist (`crates/ohci`, `drivers/usbohci`).

## Links

- [nt4-usb section 2](../designs/nt4-usb.md)
- [ip35 design section 13](../designs/ip35-nt-platform.md)
- [replan ruling 25](../plans/replan.md)
