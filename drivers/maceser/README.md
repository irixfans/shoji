# maceser

`maceser.sys`, the serial port driver for the O2's second MACE UART, installed as `serial.sys` in place of the stock driver.
The second UART is COM1; the first stays the HAL's console and debugger port. The register functions are `mace::uart` in
[`crates/mace`](../../crates/mace), host-tested; the driver body is the shared [`serialport`](../serialport) core.

Serves the O2 (IP32) with a little-endian CPU. `o2-serial` runs it in a guest: it loads, the desktop comes up and the batch moves a 4 KiB file both ways at 9600 and 115200 baud. It reports through `DbgPrint`, not the HAL console: Serial is a Start=2 service, and a `HalDisplayString` after Win32 owns the display makes the HAL take the screen back.

Why not stock `serial.sys`: it takes a controller node's port as consecutive byte registers, and the MACE UARTs' registers
are 256 bytes apart (observed: STOP 0x2E at the third register in the 2026-11-25 Setup run).

Design: polled, as [ioc3ser](../ioc3ser). On load it loops the transmitter back and sends 256 bytes at 9600 and at 115200
baud and reports `maceser: loopback at 9600 bytes ok 00000100` and the same at 115200 to the debugger. The check does not see those lines.

Install: [`oemsetup.inf`](oemsetup.inf) is the setupapi form run from `cmdlines.txt` (`rundll32 setupapi,InstallHinfSection DefaultInstall 128 <path>\oemsetup.inf`). It copies `maceser.sys` to `system32\drivers` and makes the service `maceser` (system start, group Base: the shape of `tools/ntsetup/probes/tree-svc-addservice`, observed to load at boot) beside stock Serial. The driver still reports through `DbgPrint` only. The `DisableStockSerial` section sets `Services\Serial\Start = 4`; it is not part of `DefaultInstall` and waits for probe D's outcome.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/maceser/build.sh
```

Sources: the 16550 register set; the byte lane (address XOR 7 of the big-endian lane, so lane 0) as devarc's console
measured it on QEMU's O2 (unknown on hardware); the 1.8432 MHz UART clock (115200 base) from Linux's O2 platform code
(software expectation, unchecked against the MACE manual).

Unsure: the UART clock; whether the second port interrupts (this driver is polled); the byte lane on hardware; the HAL
exporting every import the image lists (`HalGetBusData`, `HalTranslateBusAddress`, unused at run time).
