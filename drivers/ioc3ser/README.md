# ioc3ser

`ioc3ser.sys`, the serial port driver for the IOC3's port B, installed under its own file and service name beside stock `Serial`. Port
B is COM1; port A stays with the HAL as the console and debugger port. The UART logic (divisors, line control, the
byte-lane rule) is in the `ioc3::uart` module of [`crates/ioc3`](../../crates/ioc3), host-tested; the driver body is the shared
[`serialport`](../serialport) core, and this crate finds the IOC3 and supplies its register access, with the shared pieces from
[`ntglue`](../ntglue).

Serves the Origin 200 (COM1). The Origin 2000 has not been run with it.

Why not stock `serial.sys`: the IOC3's UART registers are at byte lanes the stock driver does not address (inferred; the
replan's table says so). The design's section 5.3 still gives the stock driver as the verdict. That section predates this
driver, and the notebook is the record.

Design: interrupt driven through the core in [serialport](../serialport), as [maceser](../maceser). The tree gives the port's
interrupt as the Bridge pin plus one (the IOC3's SuperIO pin on the Origin 200 and Octane, the card's INTA at its device number on
the Origin 2000's carrier). The driver asks the HAL for that level on the IOC3's PCI bus whatever adapter the tree files the node under: the Octane files its ports under
the IOC3 adapter, which NT reads as the Internal bus, where the HAL takes the number as a HEART vector. On open the driver takes the port out of DMA mode (SSCR bit 28 clear, then a 1 ms settle), sets the
port's pass-through bit in SIO_IES (bit 6 for port A, bit 15 for port B) and enables the 16550's received-data and line-status
interrupts; pending is the 16550's IIR bit 0. The pass-through is a level, so the card has nothing to acknowledge. A port whose
interrupt never announces input falls back to a 10 ms poll after three backstop ticks, and a tree without the descriptor stays
polled. On load, once the interrupt is connected, it loops one byte back and prints `ioc3ser: received by interrupt 00000001` and `ioc3ser: received by poll 00000000` when the interrupt delivered it, and the counts swapped when only the timer did. It then loops the transmitter back and sends 256 bytes at 9600 and at 115200 baud, printing
`ioc3ser: loopback at 9600 bytes ok 00000100` and the same at 115200. The baud divisor comes from a 460.8 kbaud base, the
rating the crate cites from SGI's manual. The model's UART clock is 22.1184 MHz; the real clock is unknown. On the
little-endian Bridge the registers sit at address XOR 3 (measured on QEMU's branch; unknown on hardware).

Install: [`oemsetup.inf`](oemsetup.inf) is the setupapi form run from `cmdlines.txt` (`rundll32 setupapi,InstallHinfSection DefaultInstall 128 <path>\oemsetup.inf`). It copies `ioc3ser.sys` to `system32\drivers` and makes the service `ioc3ser` (system start, group Base: the shape of `tools/ntsetup/probes/tree-svc-addservice`, observed to load at boot) beside stock Serial. System start also makes the driver's `HalDisplayString` lines safe. The `DisableStockSerial` section sets `Services\Serial\Start = 4`; it is not part of `DefaultInstall` and waits for probe D's outcome.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/ioc3ser/build.sh
```

Run: `tools/bootcheck/boot origin200-serial`. NT's own `mode` and `copy` move a 4 KiB pattern to the host at both rates and
read it back; `fc` reports no differences.

Sources: the 16550-compatible register set as the design and the crate state it; the IOC3 window offsets from the chips
reverse-engineering repository's IOC3 page (software expectation, commit not pinned here); the 460.8 kbaud rating from
SGI's manual, as the crate cites it.

Unsure: whether the IOC3's serial interrupt reaches the Bridge pin the tree names on hardware (the SIO_IR/SIO_IES bits and the SSCR step are from the shipped IRIX routines, established; the pin is a software expectation); the byte-lane rule on hardware;
stock `serial.sys` at run time with a returned address space; the Origin 2000's port B.

See the [Origin notebook](../../docs/notebooks/origint.md) and the [shared notebook](../../docs/notebooks/shared.md)
(2026-11-24, the serial run and its logs).
