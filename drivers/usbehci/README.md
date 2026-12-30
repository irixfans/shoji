# usbehci

`usbehci.sys`: finds every EHCI function by its PCI class (0c0320) on bus 0 or 1, reading functions 1 to 7 of a device whose
header type says it is multi-function (slot number = device | function << 5), up to two. For each it turns on memory decode
and bus mastering, maps BAR0, takes the firmware's hold off it through the legacy support capability when it has one
(`crates/ehci` `take_from_bios`), allocates two pages of common buffer from `HalGetAdapter` and
`HalAllocateCommonBuffer`, hands the controller to `crates/ehci`, walks its bus with `crates/usb` and binds the boot
keyboards and mice it finds with `crates/usbhid`. `ps2port` supplies the port devices (`\Device\KeyboardPort<m>` and
`\Device\PointerPort<m>`, the first free `m`), the device-map entries naming the service `usbehci`, the class driver
requests and the 15 ms timer that carries the events to `kbdclass.sys` and `mouclass.sys`. A shutdown notification stops
the controller and gives the ports to the companions.

**What it is for.** The NEC uPD720101 is two OpenHCI functions and one EHCI function (`chips` `devices/upd720101`: ids
1033:0035 and 1033:00e0, INTA, INTB and INTC, EHCI sees every port). `usbohci.sys` drives the OpenHCI functions and reaches
every full and low speed device. This driver drives the EHCI function: a high speed device on a root port, and a full or
low speed one behind a high speed hub, which it reaches through the hub's translator. Every device that is not high speed
on a root port is released to a companion with the port-owner bit, so `usbohci.sys` keeps the keyboards plugged straight in.

**Order.** `usbohci.sys` must start first: it clears an EHCI function's CONFIGFLAG so its own controllers own the ports
while they start, and this driver then sets the flag again. Started the other way round, `usbohci.sys` would clear the flag
under a running EHCI and every port would go to the companions, leaving this driver a bus with nothing on it. The I/O manager
starts system drivers by their group's place in `ServiceGroupOrder` (`Base`, `Pointer Port`, `Keyboard Port`, `Pointer Class`,
`Keyboard Class`) and not by `DependOnService`, so `oemsetup.inf` puts this service in `Keyboard Port` and the Onyx 350's Setup
leaves `usbohci` in the `Pointer Port` group text mode gives it. (With `usbehci` in `Base` and a `DependOnService` on `usbohci`
the boot log of `onyx350-usb` showed this driver ready first and `usbohci` then clearing its flag.) Setting the flag takes every port from the
companions for the length of a root port scan, so a keyboard `usbohci.sys` already bound drops off and comes back when
its port is released; `usbohci.sys` should find it again through its connection-change poll (not run).

**Class wiring.** Each of `usbohci.sys` and `usbehci.sys` makes its own port pair (`KeyboardPort0` and `KeyboardPort1`, first free). Stock `kbdclass.sys` makes one class device per port while `ConnectMultiplePorts` is 0 (its stock value; `mouclass.sys` is stock 1), and the Windows subsystem reads `KeyboardClass0`, which is `usbohci`'s port once this driver owns the devices. `oemsetup.inf` sets `Kbdclass\Parameters\ConnectMultiplePorts` to 1, so one `KeyboardClass0` serves both ports (`onyx350-usb` logs on this way).

**Polled.** Nothing is connected to the controller's interrupt (INTC, inferred from QEMU's `nec-usb-hcd` page) and USBINTR stays 0.
The poll is `ps2port`'s 15 ms timer. Key repeat and the lock LEDs work as in `usbohci.sys`: repeat in `usbhid`, the LEDs as
a SET_REPORT sent by the work item.

**Hot-plug, unload.** As `usbohci.sys`: the poll reads each root port's connection-change bit and, every second by the controller's frame counter (not by poll count, which interrupts raise), asks the
hubs on the bus; either queues one system work item that rescans. `DriverUnload` is set and runs only when no class driver
holds a port device open.

**Run.** On QEMU's Onyx 350 only: `onyx350-usb` logs on with the keyboard bound here. The controller side was read against Intel's EHCI 1.0
specification ([design](../../docs/designs/nt4-usb.md#the-ehci-side)). Hot-plug, a hub, the LEDs and the unload have not run in a guest.

**Unsure.** Never run on hardware. Whether the stock PROM sets CONFIGFLAG or holds the controller
through the legacy semaphore and the part's EHCI revision are unknown. The 256-byte BAR and HCCPARAMS `0x0000e806` are established for the NEC part by its user's manual (`crates/ehci/README.md`). The configuration dword write for
the semaphore reads the whole space and writes back the bytes up to it with the status word zero, because NT 4.0's
`HalSetBusData` writes from offset 0 (software expectation). Four interrupt pipes and 16 devices per bus, four HID
interfaces per controller. No bulk, so no mass storage.

**Build and test.**

```sh
tools/toolchain/ctr WORK sh /src/drivers/test.sh                 # host tests of the port drivers
TOOLCHAIN_IMAGE=localhost/shoji-kits tools/toolchain/ctr WORK sh -c 'ln -sfn /opt/nt/kits /w/kits; ln -sfn /opt/nt/nt4 /w/nt4; sh /src/drivers/usbehci/build.sh'
```

**Design.** [nt4-usb.md](../../docs/designs/nt4-usb.md); `crates/ehci` for the controller.
