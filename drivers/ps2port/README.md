# ps2port

The port driver core for PS/2 keyboard and mouse controllers without an 8042. It builds no `.sys`; `ioc3kbd`, `ioc4kbd`, `macekbd` and `usbohci`
link it, and each supplies its controller through the `Chip` trait (map, send, receive).

What it does: makes `\Device\KeyboardPort<m>` and `\Device\PointerPort<m>`, each at the first `m` not already taken,
writes the `KeyboardPort` and `PointerPort` device-map values with the data
`\Registry\Machine\System\CurrentControlSet\Services\<Chip::SERVICE>`, takes the class drivers' connect, disconnect,
enable and disable requests (the NT 4.0 keyboard and mouse port IOCTLs), and from a 15 ms timer reads both receive paths
and passes the bytes to the class service callbacks. A chip that returns an `irq_source` also gets its interrupt connected
(level-sensitive, shared) through `HalGetInterruptVector` and `IoConnectInterrupt`: the interrupt routine only calls the chip's
`isr`, which masks the source, and queues the same deferred routine, which unmasks it through `irq_enable` after draining. With no
source, no vector or a failed connect the port stays polled, and the 15 ms timer runs either way as the repeat clock and a
net for a lost interrupt. No chip names a source yet, so every driver is still polled. Set 2 scan codes become set 1
through the translator in [`crates/ps2`](../../crates/ps2), E0 and E1 prefixes included, because the 8042 that did this in
hardware is absent. Mouse input is three-byte packets, or four with a wheel. At start it resets both devices and prints the replies.

Events the class driver's service callback does not take, because its buffer is full, stay queued in order and are offered
again, ahead of new ones, on the next pass. Each port holds 100, the queue length it reports; an event that arrives while
its queue is full is dropped. A port that is disabled or not connected drops what it has. Mouse ports share the path.

`IOCTL_KEYBOARD_SET_INDICATORS` and `SET_TYPEMATIC` store what the class driver set (typematic outside the 2 to 30 repeats per
second and 250 to 1000 ms the port reports is refused), the queries return it, and a chip that drives them reads
`ps2port::indicators()` and `ps2port::typematic()` from its events pass; `usbohci` does. A PS/2 chip with `HOST_COMMANDS` set
(`macekbd`, `ioc3kbd`) gets them sent to its keyboard: the poll queues the LED command (0xed and the mask) and the typematic command (0xf3 and
a rate and delay byte) in [`ps2::cmd`](../../crates/ps2/src/cmd.rs) when the setting changed, sends one byte per pass, and takes the
reply bytes (0xfa, 0xfe, 0xff) off the keyboard's stream before the scan-code translator sees them. A missing reply or 0xfe resends,
at most twice, as IRIX's MACE routine does. The IOC4 does not set it: no source describes its PS/2 send path, so a keyboard on it keeps
its own LEDs and repeat.

The same chips ask their mouse for the wheel after its reset (a chip's `MOUSE_WHEEL` says otherwise; `ioc3kbd` turns it off): sample rates 200, 100 and 80, then Get Device ID, and ID 3 switches the parser to
four-byte packets. A wheel turn reaches the mouse class driver as `MOUSE_WHEEL` (0x0400) in `ButtonFlags` and the count times 120 in
`ButtonData`; the USB chips' `Pointer` carries the wheel the same way. That NT 4.0's win32k reads those fields is a software expectation (the
flag is defined in later releases' headers, not NT 4.0's public one), so the worst case is a wheel that does nothing.

First-free is right only when every lower unit is a mapped port: with the only port at `\Device\KeyboardPort3` a guest lost
its input, so the class drivers seem to expect ordinals 0 to count-1. Ours at 1 beside a stock `i8042prt` at 0 is untested.
If the pointer device cannot be made the keyboard device is deleted again.

A chip with `UNLOAD` set gets a `DriverUnload` (the I/O manager calls it only when no class driver has a port device open):
the timer and deferred routine stop first, then `wait_idle` (work the chip queued), `shutdown` (under the interrupt lock),
the interrupt is disconnected, `release` frees what `map` took, and the device-map values, shutdown notification and port
devices go. Only `usbohci` sets it.

Test: `tools/build -w WORK host-tests` runs the name allocation, device-map and event queue tests here and each driver crate's service-name test.

Sources: the NT 4.0 keyboard and mouse port IOCTLs, which the stock `i8042prt.sys` also implements (the offsets were probed
from the DDK headers); the set 2 to set 1 table in the `ps2` crate, which replaces the 8042's translation.

Unsure: how real controllers answer the reset and enable sequences, and their timing; the 15 ms poll rate under load; the
whether NT 4.0 acts on the wheel fields (above); the IOC4 mouse stays three-byte for the reason its keyboard keeps its own LEDs.

See the [Origin design, 5.2](../../docs/designs/origint-nt-platform.md#5-2-ioc3-keyboard-and-mouse-new) and the
[O2 design, 4.2](../../docs/designs/windo2-nt-platform.md#4-2-keyboard-and-mouse-new-port-driver).
