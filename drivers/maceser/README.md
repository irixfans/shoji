# maceser

`maceser.sys`, the serial port driver for the O2's second MACE UART, installed under its own file and service name beside stock `Serial`.
The second UART is COM1; the first stays the HAL's console and debugger port. The register functions are `mace::uart` in
[`crates/mace`](../../crates/mace), host-tested; the driver body is the shared [`serialport`](../serialport) core.

Serves the O2 (IP32) with a little-endian CPU. `o2-serial` runs it in a guest: it loads, the desktop comes up and the batch moves a 4 KiB file both ways at 9600 and 115200 baud. It reports through `DbgPrint` and the registry, not the HAL console: Serial is a Start=2 service, and a `HalDisplayString` after Win32 owns the display makes the HAL take the screen back.

Why not stock `serial.sys`: it takes a controller node's port as consecutive byte registers, and the MACE UARTs' registers
are 256 bytes apart (observed: STOP 0x2E at the third register in the 2026-11-25 Setup run).

Design: interrupt driven through the core in [serialport](../serialport). The tree gives the port's interrupt (MACE ISA status
bit 26, which the HAL takes as bus level 58); the driver enables the 16550's received-data and line-status interrupts
(IER 0x05) and asks the port itself whether it is pending (IIR bit 0 clear). A port whose interrupt never announces input
falls back to polling after three backstop ticks. On load it loops the transmitter back and sends 256 bytes at 9600 and at 115200
baud and reports `maceser: loopback at 9600 bytes ok 00000100` and the same at 115200 to the debugger, which the check does not see.
So it also writes two strings under `Services\maceser` for the facts file: `Loopback` (`9600 ok 256 bad 0, 115200 ok 256 bad 0`) at load,
and `Delivery` (`interrupt` or `polling`) when the port is armed. A port that falls back to polling after the three ticks changes `Delivery` to
`polling after the interrupt gave up` at the next close of a handle, because the timer's deferred routine cannot write the registry.

Install: [`oemsetup.inf`](oemsetup.inf) is the setupapi form run from `cmdlines.txt` (`rundll32 setupapi,InstallHinfSection DefaultInstall 128 <path>\oemsetup.inf`). It copies `maceser.sys` to `system32\drivers` and makes the service `maceser` (system start, group Base: the shape of `tools/ntsetup/probes/tree-svc-addservice`, observed to load at boot) beside stock Serial. The `DisableStockSerial` section sets `Services\Serial\Start = 4`; it is not part of `DefaultInstall`: `o2-serial` (2026-12-30) showed stock `Serial`, left enabled, log a resource conflict on `maceser`'s UART and leave it alone, so the section is not needed for that port.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/maceser/build.sh
```

Sources: the 16550 register set; the byte lane (address XOR 7 of the big-endian lane, so lane 0) as devarc's console
measured it on QEMU's O2 (unknown on hardware); the clock from the MACE specification (printed page 126, in the chips
repository's `platforms/ip32/mace-base.md`): a 22 MHz input through a prescaler in the scratch position, reached with the
divisor latch open, that divides by half its value. The driver writes 0x18 (a divide of 12, 1.833 MHz, a 114583 baud base)
before every divisor, so it does not depend on what the PROM left there; 0x18 is what the PROM leaves (inferred).

Unsure: the byte lane on hardware; whether MCR OUT2 gates the port's interrupt line (it is set, as Linux does); the HAL
exporting every import the image lists (`HalGetBusData`, `HalTranslateBusAddress`, unused at run time).
