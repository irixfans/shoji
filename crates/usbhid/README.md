# usbhid

The USB HID boot-protocol class driver: for each boot keyboard and mouse interface (class 3, subclass 1) on the bus it
sets the boot protocol and idle 0, opens the interrupt IN pipe and turns the eight-byte keyboard report and the
three-byte mouse report into events. Keys leave as scan code set 1 (with the 0xe0 prefix as a flag), which is what
NT's keyboard class driver takes, from a usage table covering the 101-key block, the keypad and the modifiers.

**Hot-plug.** `Hid::rescan` runs the bus rescans, `unbind`s the pipes of the devices that left and binds what arrived; `bind`
skips an interface already bound. A removed keyboard or mouse cannot report that its keys came up, so `unbind` queues the
releases and the next `poll` delivers them, which keeps a key from sticking in the class driver.

**Hardware.** Any USB boot keyboard or mouse; the Origin 300's IO-8 keyboard and mouse through `ohci`.

**Sources.** Device Class Definition for HID 1.11 (appendices B, C and E and section 7.2) and HID Usage Tables 1.12 (table 12,
the button page), both in the Library under `library/cache/standards/usb/` (`hid1_11.pdf`, `hut1_12v2.pdf`). The usage tables
carry no scan codes: the set 1 values are the IBM PC/AT set NT's class driver uses, checked against `crates/ps2`'s table and
against the usage-to-key table of Linux `drivers/hid/hid-input.c` (every usage but Pause agrees). The page of each fact is in the
[design](../../docs/designs/nt4-usb.md#10-checked-against-the-specifications).

**Build and test.**

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p usbhid -p ohci
```

The `ohci` run drives it end to end over the controller simulation.

**Unsure.** No report descriptor parsing: a keyboard or mouse that has no boot interface is not bound. Pause has no
boot-report encoding; the wheel, extra buttons and the LEDs are not handled; a held key is not repeated.

**Design.** [nt4-usb.md](../../docs/designs/nt4-usb.md).
