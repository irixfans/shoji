# USB for NT 4.0 on SGI machines

NT 4.0 has no USB. The Origin 300's IO-8 has no PS/2 ports (see the [IP35 notebook](../notebooks/ip35.md)), so its
keyboard and mouse are USB devices on a Lucent OHCI, and so, likely, are the Fuel's and the Tezro's. This is a
general USB stack in Rust, with the Origin 300's keyboard and mouse as its first customers.
[Existing stacks](../research/nt4-usb-stacks.md): none serves MIPS or is licensable to us, so we write our own.

## 1. Shape

```
  kbdclass.sys / mouclass.sys        (stock Microsoft)
        ^ connect, enable, class service callbacks
  usbohci.sys  ----- ps2port core: the two port devices, IRPs, the 15 ms poll timer
        |
        +-- usbhid   boot keyboard and mouse: reports to scan code set 1 events and buttons
        +-- usb      descriptors, standard and hub requests, the bus walk, hubs behind hubs
        +-- ohci     OpenHCI 1.0a: registers, HCCA, EDs and TDs, root hub, one pool of DMA memory
  usbehci.sys  ----- the same, over ehci: EHCI 1.0 for the NEC card's high speed function, full and low speed devices left to its OpenHCI companions
        +-- ehci     queue heads and qTDs, split transactions behind a high speed hub, the legacy hand-off
```

Each box is a host-tested crate except the top two, which are NT glue. A crate sees only the one below it through
a trait: `usb::HostController` (control transfers, interrupt pipes, root hub ports, and a `bulk` method that
controllers without bulk refuse) and `ohci::Pool` (descriptor memory by offset) with `mmio::Block` for registers.
That is how EHCI, UHCI or a different class driver slot in later without touching the rest.

| Crate | Does | Tested by |
|---|---|---|
| `crates/ohci` | controller reset and hand-off, lists, control and interrupt transfers, root hub | a software OpenHCI written from the specification (`ohci/src/sim.rs`), over the simulated topology |
| `crates/usb` | `Setup`, descriptor parsing, `Bus::scan_root` (debounce, reset, address, configure, hub walk) | `usb::sim`: a root hub, keyboard, mouse and hubs, at transfer level |
| `crates/usbhid` | boot protocol binding, keyboard and mouse report parsing, HID usage to set 1 | report tables, and end to end through the controller simulation |
| `crates/ehci` | EHCI controller for the NEC uPD720101's high speed function: legacy hand-off, schedules, control and interrupt transfers, split transactions | a software EHCI in the crate's tests; never run on a guest |
| `drivers/usbohci` | `usbohci.sys`: finds the controller, maps it, builds the pool, runs the bus walk, feeds `ps2port` | boot check `origin300-usb` (refused until the stage names the USB nodes) |
| `drivers/usbehci` | `usbehci.sys`: the same for the EHCI function; must start after `usbohci.sys` | boot check `onyx350-usb` (the NEC card's BAR size 256 B, HCCPARAMS `0x0000e806` and a clear configure flag are the model's, rated inferred; never run on a guest) |

## 2. Binary names (ruling 2: device name in 8.3 form; the owner named `usbohci.sys` on 2026-11-26)

- `usbohci.sys`: host controller, core, hub and HID boot class in one image, as the first stack. Registers the port
  devices `\Device\KeyboardPort0` and `\Device\PointerPort0` that `kbdclass` and `mouclass` open, exactly as
  `ioc3kbd.sys` does.
- `usbstor.sys` (later): mass storage as a second image that asks `usbohci.sys` for bulk pipes through an internal
  IOCTL interface, presenting a SCSI port to the stock disk class driver. Not designed further here.

## 3. Presentation to kbdclass and mouclass

`ps2port` already implements the port side of both class drivers (connect, enable, attributes, typematic, translation)
and a poll timer. It assumed PS/2 bytes. It gains a second kind of chip: one that reports events (a set 1 scan code with
a prefix flag and a break flag, and mouse buttons and movement) and skips the PS/2 device reset. `usbohci.sys` supplies
`Chip::events` and `usbhid` produces the events, so no scan code translator is needed for USB and the PS/2 path is
unchanged in behaviour (the images differ after the change; `origin200-desktop` is the check).

A USB keyboard reports only changes, so `usbhid` repeats a held key from the poll at the typematic rate and delay the class driver set (a PS/2
keyboard repeats itself), and sends the lock LEDs as a boot-keyboard output report (SET_REPORT); a hot-plugged keyboard gets the LEDs too. The
mouse's fourth report byte is the wheel, a signed count positive away from the user, which `ps2port` hands the class driver as `MOUSE_WHEEL` with
the count in units of 120; that NT 4.0 acts on it is a software expectation. Hot-plug is a rescan from a system work item after the poll sees a
root-port change (every poll) or a hub change (about once a second), with release events queued for what left. All of it is host-tested over the
controller simulations; none of it has run in a guest. Extra buttons stay unhandled (boot protocol only), and no report descriptor is parsed.

## 4. DMA and byte order

All controller memory (HCCA, EDs, TDs, setup and data buffers, interrupt report buffers) is one 4 KiB common buffer from
`HalGetAdapter` (a bus master with scatter/gather) and `HalAllocateCommonBuffer`, which returns the buffer's virtual
address and its bus address through the Bridge direct map. A control transfer's data stage is copied through the pool,
so no MDL or map register is needed, and `ohci::Pool::bus_base` is the logical address the HAL gave.

Byte order: the CPU is little-endian, the XBridge is in little-endian system mode with the device's swap bits clear (the
HAL's initialisation, `ip35/hal/src/init.rs`), and OHCI structures are little-endian words in memory, so a plain `u32` store
is what the controller reads. Registers are 32-bit accesses at natural offsets from BAR0. Whether real hardware needs a
swap setting for this slot is an open question for the reverse-engineering effort below; the model and the HAL's
direct map are the only evidence, and little-endian DMA through the XBridge has been run on the model only for the
disk (`ql10wnt`) so far.

## 5. Interrupts

First version: polled. The 15 ms timer of `ps2port` calls the controller's poll, which reads each pipe's TD and the done
queue's acknowledge bit. No interrupt is connected, because the HAL does not route head F's pins (the IOC3 is polled for the
same reason) and the IO-8's wiring is not known (below).

Interrupt mode, when the route is known: `HalGetInterruptVector` for the controller's INTA at bus 1, `IoConnectInterrupt`,
an ISR that reads `HcInterruptStatus`, acknowledges and queues a DPC, enabled sources WDH and RHSC. The DPC does what the poll does.

## 6. Hand-off from firmware

OpenHCI 5.1.1: if `HcControl.IR` is set a system management driver owns the controller, so set `OwnershipChangeRequest` and wait up
to a second for IR to clear; then reset (`HCR`), program `HcFmInterval` with the toggle flipped, `HcPeriodicStart` at 90 %,
`HcLSThreshold` 0x628, the HCCA and list heads, and move to USBOPERATIONAL within the 2 ms the specification allows. The
ARC stage and the HAL never touch the controller, and the IP35 PROM's own use ends before NT starts. Shutdown:
`usbohci.sys` registers for shutdown and puts the controller in USBRESET, so that it does not keep writing the frame number into
memory the next boot owns. The driver sets `DriverUnload` (`ps2port`'s teardown, host-tested for its order): the I/O manager calls it only once no file object is open on the port devices, which `kbdclass.sys` and `mouclass.sys` keep, so it does not run under a logged-on NT. A software expectation; not run in a guest.

## 7. Test bench

The simulated controller is written from OpenHCI chapters 4 to 7, never from QEMU's model (ruling 24). It is strict on purpose:
it refuses a DMA address outside the pool, misaligned EDs and TDs, a TD queued without NotAccessed, a control list walked
without ControlListFilled, wrong toggles in the stages of a control transfer and a wrong speed bit; it overwrites a retired
TD's NextTD with the done queue link, as hardware does, so a driver that reads it afterwards fails. QEMU's `lucent-ohci` with
`usb-kbd` and `usb-mouse` is the second bench: the `origin300-usb` boot check types the logon and clicks through the
desktop over it.

## 8. Later

UHCI behind the same `HostController` trait; bulk transfers in `ohci` and `ehci` (ED and list code exists for the control list and carries over);
mass storage; several OpenHCI controllers' sharing of one hub walk. EHCI and hot-plug are built (section 3 and `crates/ehci`), not run in a guest.

## 9. What reverse engineering answered, and what is still open

The graphics reverse-engineering notes' effort folded its USB answers into [the IP35 design](ip35-nt-platform.md#5-2-keyboard-and-mouse) after this design's first draft
(read after the code was written; the stack agrees with it):

- **Hub on root port 1, keyboard on its port 1 and mouse on its port 2** (the Onyx 300 guide's hardware paths; the Origin 300 is **inferred** to match). The
  hub class and the bus walk were written for external hubs from the start, and the QEMU run found a hub in the way too.
- **Interrupt**: XBridge input 5 (INTA of device 5), a software expectation; delivery is shown on a Fuel only. Interrupt mode is still unwritten (section 5).
- **Revision**: PCI revision 0x10, OHCI 1.0, legacy-support bit set. The driver accepts HcRevision 0x10 and does not touch the legacy registers.
- **What IRIX does that the specification does not say**: reset, 10 microseconds, HcControl 0, 10 ms, HCCA, HcControl 0x3c, largest data packet and periodic start from
  the frame interval, operational, clear pending interrupts, enable 0xc000001b; root hub descriptor A 0x900, descriptor B 0xffff0000, clear every port's power, then power
  ports one at a time waiting up to a second each; 32-bit accesses; for a Lucent 5801 or 5802 on a bridge, the bridge's PCI retry hold field set to 4 and a hub timeout field
  written (effect unknown). Which of it the stack now does is in [section 10](#10-checked-against-the-specifications).

Still open:

1. XBridge device register settings for slot 5 (swap, prefetch, precise, real-time bits) that a little-endian host should use for DMA.
2. PCI Command and Status after reset, BAR0 size, subsystem identity (the `chips` page marks them unknown).
3. Whether the Fuel and the Tezro use the same part, or another OHCI or EHCI.

## 10. Checked against the specifications

The USB 2.0 and HID 1.11 parts of the first version were written from memory. The three public documents are now in the document library (fetched from usb.org on
2026-11-25 with `library-fetch`; the USB archive's member `usb_20.pdf` is the 650-page text of 27 April 2000):

| Document | Library path | sha256 |
|---|---|---|
| Universal Serial Bus Specification Revision 2.0 | `library/cache/standards/usb/usb_20.pdf` (member of `usb_20_20240927.zip`, `0c34cb53...`) | `d39698a3...1d89f61` |
| USB 2.0 errata of 28 May 2002 | `library/cache/standards/usb/usb_20_errata_2002_05_28.pdf` | `0d5d8aa0...2cabf481` |
| Device Class Definition for HID, 1.11 (27 June 2001) | `library/cache/standards/usb/hid1_11.pdf` | `206272da...795d36` |
| HID Usage Tables 1.12 (28 October 2004) | `library/cache/standards/usb/hut1_12v2.pdf` | `a9d9e9ea...39d83811` |

Page numbers below are the documents' printed ones (HID 1.11's are its own, ten less than the PDF's). Every row was read against the text; the first four are fixed in this change.

| Fact the code relies on | Text | Result |
|---|---|---|
| Endpoint `wMaxPacketSize`: bits 10..0 are the packet size, bits 12..11 count extra high-speed transactions | USB 2.0 table 9-13, p. 271 | **Wrong**: the whole word was kept. Masked in `Config::parse` |
| A full- or low-speed interrupt endpoint is serviced within `bInterval` ms (1 to 255); the host guarantees a maximum service period | 9.6.6, p. 271; 5.7, p. 48 | **Wrong**: the periodic table visited a pipe every 8 ms whatever `bInterval` said. All 32 slots now lead to the chain: every frame |
| A connection counts after 100 ms (TATTDB) that restart on a disconnect | 7.1.7.3, p. 150 | Root ports right. **Wrong** for hub ports, which waited 100 ms once without looking again. `hub_debounce` re-reads the status and restarts on a change bit |
| A root port signals reset for 50 ms (TDRSTR) in pulses of at least 10 ms (TDRST) less than 3 ms apart (TRHRSI); OpenHCI's pulse is 10 ms | 7.1.7.5, p. 153; table 7-13, p. 186; OpenHCI 7.4.4 | **Wrong**: one 10 ms pulse. Five now, back to back. A hub port's reset is the hub's TDRST of 10 to 20 ms, which was right |
| Setup packet: 8 bytes, little-endian fields, bit 7 direction, bits 6..5 type, bits 4..0 recipient | table 9-2, p. 248 | Right |
| GET_STATUS 0, CLEAR_FEATURE 1, SET_FEATURE 3, SET_ADDRESS 5, GET_DESCRIPTOR 6, SET_CONFIGURATION 9; descriptor types 1, 2, 4, 5 | tables 9-3 to 9-5, pp. 250-251 | Right |
| GET_DESCRIPTOR: type in the high byte of wValue, index in the low; the device returns at most wLength bytes | 9.4.3, p. 253 | Right |
| Device descriptor offsets (bcdUSB 2, class 4, subclass 5, protocol 6, bMaxPacketSize0 7, vendor 8, product 10, bcdDevice 12, configurations 17); the packet size is 8, 16, 32 or 64 | table 9-8, pp. 262-263 | Right; eight bytes are enough to learn it |
| Configuration descriptor: wTotalLength at 2, bConfigurationValue at 5; the interfaces and their endpoints follow in one reply | table 9-10, p. 265; 9.4.3, p. 253 | Right |
| Interface descriptor: number 2, alternate setting 3, class 5, subclass 6, protocol 7 | table 9-12, pp. 268-269 | Right; alternate 0 is the one in force after SET_CONFIGURATION |
| Endpoint descriptor: address 2 (bit 7 IN), attributes 3 (bits 1..0 = 3 for interrupt), packet size 4, interval 6 | table 9-13, pp. 269-271 | Right apart from the mask above |
| Reset recovery: 10 ms before the first request | 9.2.6.2, p. 246; 7.1.7.3, p. 151 | Right |
| SET_ADDRESS: the address changes after the status stage, 50 ms to finish, then 2 ms of recovery | 9.4.6, p. 256; 9.2.6.3, p. 246 | Right |
| Request time limits: 50 ms with no data stage, 500 ms to the first data packet, 5 s at most | 9.2.6.1 and 9.2.6.4, p. 246 | Right: the controller waits a second per transfer |
| SET_CONFIGURATION: configuration value in the low byte of wValue; endpoint halt and toggle start clean | 9.4.7, p. 257; 9.4.5, p. 256 | Right; the pipes open after it |
| Hub class code 9; at most five non-root hubs in a chain | 11.23.1, p. 408; 4.1.1, p. 16 | Right (`MAX_DEPTH`) |
| Hub class requests: bmRequestType 0xa0, 0xa3 and 0x23; feature selectors PORT_RESET 4, PORT_POWER 8, C_PORT_CONNECTION 16, C_PORT_RESET 20 | tables 11-15 to 11-17, pp. 420-422 | Right |
| Hub descriptor: bNbrPorts at 2, bPwrOn2PwrGood at 5 in 2 ms units | table 11-13, pp. 417-418 | Right |
| wPortStatus bit 0 connected, 1 enabled, 8 power, 9 low speed (meaningful only once enabled); wPortChange bit 0 connection, bit 4 reset | tables 11-21 and 11-22, pp. 427-431 | Right |
| Wait bPwrOn2PwrGood x 2 ms after powering a port before using it | 11.23.2.1, p. 418 | Right (at least 100 ms here) |
| Boot interface subclass 1, protocol 1 keyboard, 2 mouse, interface class 3 | HID 1.11 4.2 and 4.3, pp. 8-9; E.3, p. 67 | Right |
| SET_PROTOCOL is 0x0b and SET_IDLE 0x0a, bmRequestType 0x21; protocol 0 is boot; devices start in report protocol, so the host sets it every time; idle duration is the high byte of wValue in 4 ms units, 0 meaning only on change | 7.2, pp. 50-51; 7.2.4, pp. 52-53; 7.2.6, p. 54 | Right. A keyboard must support idle (appendix C, p. 62); a mouse may stall it, which the driver ignores |
| Boot keyboard report: modifier byte (usages 0xe0 to 0xe7 in bits 0 to 7), a reserved byte, six key usages; ErrorRollOver (usage 1) fills every array slot when too many keys are down; order within a report means nothing | appendix B.1, pp. 59-60; appendix C, pp. 62-63 | Right |
| Boot mouse report: byte 0 buttons 1 to 3 in bits 0 to 2, byte 1 X, byte 2 Y, signed and relative, optional further bytes | appendix B.2, p. 61 | Right. The table there says bits 4 to 7 are device specific; the descriptor above it makes bits 3 to 7 constant, and the driver masks with 7 either way |
| Button 1 is the primary (left), 2 the secondary (right), 3 the tertiary (middle) | HID Usage Tables table 14, p. 67 | Right |
| Lock LEDs: SET_REPORT is 0x09, bmRequestType 0x21, report type 2 (output) in the high byte of wValue, report id 0 in the low, interface in wIndex; one byte, Num Lock bit 0, Caps Lock bit 1, Scroll Lock bit 2, absolute | HID 1.11 7.2.1 and 7.2.2, pp. 51-52; appendix B.1, p. 60 | Right |
| Positive Y means down | not stated in HID 1.11 or the usage tables | Convention of real mice; the clicks in `origin300-usb` land on their targets. **Unverified in text** |
| Keyboard usages 0x04 to 0x65 and the modifiers | usage tables table 12, pp. 53-58 | Each of the 97 entries names the key the table gives that usage. The tables give no scan codes: set 1 codes were compared with the usage-to-key table of Linux `drivers/hid/hid-input.c` (Library root `linux`, `db2ddb87`) and `xtkbd.c`, whose key codes up to 0x58 are the set 1 codes: all agree, and the usages whose Linux key code is above 88 are exactly the ones we send with the 0xe0 prefix. Pause (0x48) has a multi-byte sequence and no entry |

Not covered by any of the four texts: the OpenHCI side (read earlier), and the interrupt IN buffer size: the driver reads at most 8 bytes per report, which fits the boot reports
(a boot keyboard's must not exceed 8, HID 1.11 appendix B, p. 59) and a low-speed endpoint (8 bytes, USB 2.0 5.7.3, p. 48) but would overrun a full-speed mouse with a longer report.

### The EHCI side

`crates/ehci` was written from Linux's headers and driver. Intel's Enhanced Host Controller Interface Specification for USB, revision 1.0 (12 March 2002), is in the
Library as `library/cache/datasheets/intel-ehci-specification-1.0.pdf` (sha256 `dc76e778...3329c5e1`), and on 2026-12-30 the crate was read against it. Pages are the printed ones, ten less than the PDF's.

| Fact the code relies on | Text | Result |
|---|---|---|
| Every queue head in the periodic list has a non-zero S-mask, and every queue head a non-zero multiplier; a zero gives undefined results | 3.6.2, pp. 48-49; 4.10.7, p. 88 | **Wrong**: the halted queue head the whole frame list leads to had zeros in both. It now has S-mask 0x01 and multiplier 1, and the simulation reports one without |
| CAPLENGTH byte 0, HCIVERSION bits 31..16, N_PORTS 3..0, PPC bit 4, 64-bit flag bit 0, EECP bits 15..8 and at least 0x40 | 2.2.1 to 2.2.4, pp. 13-16 | Right |
| Operational offsets 0x00 to 0x18, 0x40 and 0x44 + 4 x (port - 1); every USBCMD, USBSTS and PORTSC bit in `regs.rs` | 2.3, pp. 17-30 | Right |
| HCRESET only while halted; a controller halts within 16 microframes of Run going to 0 | 2.3.1, p. 20 | Right (waits 16 ms) |
| Start-up: segment, interrupts, frame list, run, CONFIGFLAG last; the schedules may be on before the first port is reset | 4.1, pp. 53-54; 2.3.8, p. 25 | Right |
| Port reset: write reset 1 and enable 0 together, hold for the USB reset time, write 0, wait up to 2 ms; enabled afterwards means high speed | 2.3.9, p. 28 | Right |
| Line status K on a connected, disabled port is a low speed device: release it without a reset. A port still disabled after reset is full speed: release it | 2.3.9, p. 28; 4.2.2, p. 56 | Right |
| Setting CONFIGFLAG takes every port, clearing it gives them all back; a released port returns to the EHCI on disconnect | 4.2.1 and 4.2.2, pp. 55-56 | Right |
| Port power is stable within 20 ms | 2.3.9, p. 26 | Right |
| qTD token and queue head fields; the C flag only for a full or low speed control endpoint; error count not 0 for one; no NAK reload on an interrupt endpoint | 3.5.3, pp. 42-44; 3.6.2, pp. 47-49; 4.10.3, p. 83 | Right |
| A split interrupt with S-mask 0x01 completes in microframes 2 to 4, C-mask 0x1c | 4.12.2.1, pp. 92-94 | Right: the specification's own example |
| A short packet takes the alternate pointer, or the next pointer when the alternate is terminated; an inactive qTD is not taken into the overlay | 4.10.2, p. 81 | Right. The driver also handles a controller that does take it, as Linux does |
| Unlink, ring the doorbell, wait for the status bit, acknowledge it before the next ring | 4.8.2, pp. 72-73 | Right |
| FRINDEX bits 13..3 count frames | 2.3.4, pp. 23-24 | Right |

Three places differ from the text and are left as Linux has them. A control transfer that times out is unlinked while still active, where 4.8.2 (p. 72) deactivates it first; the doorbell still
keeps its memory from being reused early. The OS semaphore is set only when the BIOS one is, where 5.1 (p. 122) has the OS always set it; on the NEC part the BIOS one resets clear.
The asynchronous list's halted head keeps a zero multiplier, which 4.10.3 (p. 82) lets a controller ignore on that list.

### What reverse engineering says IRIX does, and what the stack does now

From `chips` `platforms/ip35/usb-ohci.md` and `software/kernel/ip35/usb-ohci-driver.md` (commit `0b4d0baf`). Each is a **software expectation**, a reading of shipped code and not a measurement of the part.

| IRIX | Stack | Why |
|---|---|---|
| `HcRhDescriptorA` = 0x900 (per-port power switching and over-current reporting, power-good time 0), `HcRhDescriptorB` = 0xffff0000 | Adopted in `Ohci::init`. The USS-312 data sheet (table 45, PDF p. 21) resets A to the same bits with a power-good time of 0x10, so the write changes only that field; the driver reads it first and still waits the 32 ms | Safe: the fields are R/W for the driver (OpenHCI 7.4.1, 7.4.2) |
| Clear every port's power, wait 10 ms, then set power on one port at a time and wait up to a second for the bit | Adopted in `Bus::scan_root` and `Ohci::root_port_power`. A device the firmware had left configured comes back at the default address. SetGlobalPower is written only when the part reads back ganged switching | See the run on QEMU in the [IP35 notebook](../notebooks/ip35.md) |
| Enable 0xc000001b in `HcInterruptEnable` (master, ownership change, scheduling overrun, writeback done head, resume detect, unrecoverable error), root hub status change added later | **Not adopted.** The driver polls: with the master enable set and no interrupt connected, the first retired TD would raise a level interrupt nobody clears. It belongs to the interrupt mode (section 5), whose route is still unknown | Writing it without a handler is the unsafe part |
| For a Lucent 11c1:5801 or 5802 on a bridge: PCI retry hold field (bus timeout register 0xc0, bits 20:16) = 4, and a Hub field written to 0x4e20 | The retry hold is adopted in the ARC stage's IP35 front-end (`devarc/src/ip35.rs`), next to where it finds the controller, as the PROM's stand-in for IRIX's bridge attach. The Hub field is not: its register and meaning are unknown here. OpenBSD does the retry hold alone, saying the USS-302 and USS-312 need a longer one | Model has the register (reset 1) |

## 11. Status

2026-11-25: `origin300-usb` passes on QEMU's `origin300` (see the [IP35 notebook](../notebooks/ip35.md#2026-11-25)), and again after the specification check of section 10 (four fixes, IRIX's start-up adopted in part). 43 host tests pass.
Built since, host-tested and not run in a guest: key repeat, LEDs, the wheel, hot-plug, EHCI and `usbehci.sys`.
Open: the interrupt route and DMA swap settings (section 9), real hardware (never run), bulk and mass
storage, UHCI, the Fuel and Tezro. The `ioc3kbd.sys` image is no longer byte-identical after the `ps2port` change; `origin200-desktop` passes with it.
