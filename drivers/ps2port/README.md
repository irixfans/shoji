# ps2port

The port driver core for PS/2 keyboard and mouse controllers without an 8042. It builds no `.sys`; `ioc3kbd`, `ioc4kbd`, `macekbd` and `usbohci`
link it, and each supplies its controller through the `Chip` trait (map, send, receive).

What it does: makes `\Device\KeyboardPort<m>` and `\Device\PointerPort<m>`, each at the first `m` not already taken,
writes the `KeyboardPort` and `PointerPort` device-map values with the data
`\Registry\Machine\System\CurrentControlSet\Services\<Chip::SERVICE>`, takes the class drivers' connect, disconnect,
enable and disable requests (the NT 4.0 keyboard and mouse port IOCTLs), and from a 15 ms timer reads both receive paths
and passes the bytes to the class service callbacks. It is polled; no interrupt is enabled. Set 2 scan codes become set 1
through the translator in [`crates/ps2`](../../crates/ps2), E0 and E1 prefixes included, because the 8042 that did this in
hardware is absent. Mouse input is three-byte packets. At start it resets both devices and prints the replies.

First-free is right only when every lower unit is a mapped port: with the only port at `\Device\KeyboardPort3` a guest lost
its input, so the class drivers seem to expect ordinals 0 to count-1. Ours at 1 beside a stock `i8042prt` at 0 is untested.
If the pointer device cannot be made the keyboard device is deleted again.

Test: `tools/build -w WORK host-tests` runs the name allocation and device-map tests here and each driver crate's service-name test.

Sources: the NT 4.0 keyboard and mouse port IOCTLs, which the stock `i8042prt.sys` also implements (the offsets were probed
from the DDK headers); the set 2 to set 1 table in the `ps2` crate, which replaces the 8042's translation.

Unsure: how real controllers answer the reset and enable sequences, and their timing; the 15 ms poll rate under load; the
mouse has no wheel.

See the [Origin design, 5.2](../../docs/designs/origint-nt-platform.md#5-2-ioc3-keyboard-and-mouse-new) and the
[O2 design, 4.2](../../docs/designs/windo2-nt-platform.md#4-2-keyboard-and-mouse-new-port-driver).
