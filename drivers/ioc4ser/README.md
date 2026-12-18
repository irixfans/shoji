# ioc4ser

`ioc4ser.sys`, the serial port driver for the IOC4's UART 1, installed under its own file and service name beside stock `Serial`. UART 1 is COM1; UART 0 stays with the HAL as the console and debugger port. The 16550 registers, the divisor rule and the clock choice are `ioc4::uart` in [`crates/ioc4`](../../crates/ioc4), host-tested; the driver body is the shared [`serialport`](../serialport) core, and this crate finds the IOC4 and supplies its register access.

Serves the Origin 350 (and, by the same IO9, the Onyx 350 and Tezro) in NT's bus numbering: the IOC4 is configuration device 1 of PIC head 0, PCI bus 0. IOC4 chip revision `0x53` in the published Origin 350 captures. Nothing here has run on silicon; QEMU's Origin 350 is the only machine it has run on.

Design: interrupt driven through the core in [`serialport`](../serialport), as [`maceser`](../maceser). The tree's UART 1 node gives the interrupt as the IOC4's INTA Bridge pin plus one; the driver sets UART 1's pass-through bit (bit 6 of its byte, 0x4000) in the serial enable-set word at BAR0 `+0x10`, enables the 16550's received-data and line-status interrupts and asks the 16550's IIR whether it is pending. A port whose interrupt never announces input falls back to a 10 ms poll after three backstop ticks, and a tree without the node stays polled. On load, once the interrupt is connected, it loops one byte back and prints `ioc4ser: received by interrupt 00000001` and `ioc4ser: received by poll 00000000` when the interrupt delivered it, and the counts swapped when only the timer did. It then loops the transmitter back and sends 256 bytes at 9600 and at 115200 baud, printing `ioc4ser: loopback at 9600 bytes ok 00000100` and the same at 115200. The UART clock is assumed to be 66.67 MHz (`ioc4::uart::CLOCK_66`; IRIX takes it from the PIC's speed field, which the driver does not read), and the divisor is IRIX's `(clock + 8 baud) / (16 baud)`, refused when it misses the rate by more than 1 percent. The byte registers sit at their address xor 3 (`ioc4::BYTE_LANE`, the rule R inference). Opening COM1 discards what arrived while it was closed (the timer drains the receiver at all times).

Install: [`oemsetup.inf`](oemsetup.inf) is the setupapi form run from `cmdlines.txt` (`rundll32 setupapi,InstallHinfSection DefaultInstall 128 <path>\oemsetup.inf`). It copies `ioc4ser.sys` to `system32\drivers` and makes the service `ioc4ser` (system start, group Base: the shape of `tools/ntsetup/probes/tree-svc-addservice`, observed to load at boot) beside stock Serial. System start also makes the driver's `HalDisplayString` lines safe. The `DisableStockSerial` section sets `Services\Serial\Start = 4`; it is not part of `DefaultInstall` and waits for probe D's outcome.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/ioc4ser/build.sh
```

Run: `tools/bootcheck/boot origin350-prom-desktop` and `tezro-prom-desktop` install it and wait for the loopback lines. `origin350-serial` moves data: UART 1 on a host socket, a command window, NT's `mode` and `copy` of a 4 KiB pattern file to the host and from it at 9600 and 115200 baud, `fc` on the copies, and QEMU's trace of the divisor writes (217 and 18).

Sources: the chips reverse-engineering repository's IOC4 pages at `c09ef8ec` (`byte-lanes.md`, `uart-clock.md`: the lane layout, the IRIX divisor and its refusal rule, OpenBSD's clock bit); OpenBSD's `iof.c` and `com_iof.c` for the structure. QEMU's IOC4 is the test bench, not a source.

Unsure:
- The clock. IRIX and the PROM take it from the PIC's speed field and never read `+0x24`; the driver assumes 66.67 MHz (inferred). QEMU's Origin 350 reports 33.33 MHz and its Tezro 66.67 MHz, both approximations by its manual page. The divisor changes nothing a guest sees on the model; it matters on silicon.
- Which IOC4 UART reaches which connector on a real IO9 (the product guides do not say), and whether UART 1 works in PIO mode without the serial control word the DMA driver writes.
- The byte lane on silicon, and whether the UART's interrupt reaches the INTA pin the tree names (the bit position is inferred from OpenBSD).

See [the Origin 350 design, 5.3](../../docs/designs/ip35-nt-platform.md) and the [ip35 notebook](../../docs/notebooks/ip35.md).
