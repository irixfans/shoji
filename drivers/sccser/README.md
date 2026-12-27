# sccser

`sccser.sys`, the serial port driver for the Zilog SCC the Indy (IP24) and Indigo2 (IP22) carry in their IOC2. It is its own
service beside stock `Serial` (service `sccser`, group `Base`, start 1), not a stand-in for `serial.sys`: stock `serial.sys`
drives 16550s and the SCC is not one, so it pokes the chip with the wrong registers (the Indy's STOP 0x1E). The register
functions are `z85c30::com` and `z85c30::ioc2` in [`crates/z85c30`](../../crates/z85c30), host-tested against a simulated chip;
the driver body is the shared [`serialport`](../serialport) core, which does what stock `Serial` does before it touches a
register: reads the firmware's SerialController nodes, leaves out the port `*KdComPortInUse` names (channel B, the HAL's
debug port, when the HAL sets it), claims the rest in one `IoReportResourceUsage` list and creates `\Device\Serial<m>` and
`COM<n>` for each, written to `SERIALCOMM`.

**Ports.** Channel B (command `0x1fbd9830`, data `+4`) is first, so COM1 when the debugger does not hold it; channel A
(`0x1fbd9838`) is second. Each claims eight bytes. Where no node lists a port the claim uses these ranges.

**Clock.** The baud time constant comes from a 3.672 MHz input, the figure the Indigo's PROM, IRIX and Linux's IP22 driver all use
for the baud generator, which they leave on its RTxC source (WR11 `0x50`, WR14 `1`: bit 1 clear; inferred from the bit's name).
The IOC2's clock select (DMA_SEL, bits 5:4) moves PCLK, not that input, so the driver neither reads it nor refuses an external setting. A
rate the generator cannot make within 3% is refused with an invalid-parameter status, so 115200 does not work (and 57600 is
0.4% off at a time constant of 0) while 9600, 19200 and 38400 do.

**No load-time loopback.** The serial core's self-test (`Chip::SELF_TEST`) is off: it loops bytes back through the SCC's local loopback
(WR14 bit 4), which neither IRIX's serial driver nor the Indy and Indigo2 PROMs set (chips `devices/z85c30`, "Who uses it"). The driver
prints `interrupt connected, port <n>` or `polled, port <n>` for each port instead.

**Interrupts.** The tree's SerialController nodes list the SCC's interrupt (the IOC2's mappable interrupt 0 bit 5 behind local interrupt
0 bit 7, which the HAL's `HalGetInterruptVector` turns into one vector). Both channels connect that vector, shared, and each asks
its own channel's RR0 (a character waiting) whether it is the one, so the shared RR3 and its pointer are never touched. The driver
sets the master interrupt enable (WR9 bit 3, which the PROM leaves off), ends any interrupt under service and enables received
characters (WR1); the interrupt routine silences the channel (WR1 clear) and the deferred routine drains the receiver and enables
it again. There is no WR2 vector: the IOC2 routes the line without an acknowledge cycle, as IRIX's driver uses it. A port whose
interrupt never announces input falls back to the 10 ms poll after three backstop ticks, and a node with no interrupt stays
polled. The SCC holds three received characters, so a polled port loses a burst of more than three inside one poll interval.

At port close the driver writes `Services\sccser\Received`, the bytes taken since load by interrupt and by poll; the serial checks
read it back. In the passing runs of 2026-12-27 it was 8532 and 14 on the Indy, 8507 and 7 on the Indigo2.

**Install.** [`oemsetup.inf`](oemsetup.inf) is the setupapi form run from `cmdlines.txt`: `rundll32 setupapi,InstallHinfSection
DefaultInstall 128 <path>\oemsetup.inf` copies `sccser.sys` to `system32\drivers` and makes the service
(the same shape as `tools/ntsetup/probes/tree-svc-addservice`, observed to load at boot). The `DisableStockSerial` section
sets `Services\Serial\Start = 4`; it is not part of `DefaultInstall` and is for probe D's outcome.

**Unknown, and not guessed.** Whether the HAL reports the UART ranges and sets `KdComPortInUse`; the register reset
values; whether the connector wires DSR or the ring indicator (both read clear); whether the byte lane is the word's lowest
byte on a little-endian CPU, as the IOC specification's addresses say (untried). Mark and space parity are refused: the SCC has
no mode for them.

**Sources.** IOC specification (`irix-artifacts:bukosek.si/sgi-indy/indy-public-specs-20260819-ioc.pdf`, 4.1 and 4.6); chips
`devices/z85c30/` at `e6d0131f`; `docs/designs/windy-nt-platform.md` 5.4 and 5.6 for the node the tree is to carry.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
TOOLCHAIN_IMAGE=localhost/shoji-kits tools/toolchain/ctr $W sh -c 'ln -sfn /opt/nt/kits /w/kits; ln -sfn /opt/nt/nt4 /w/nt4; sh /src/drivers/sccser/build.sh'
```

Test: `tools/toolchain/ctr $W sh /src/drivers/test.sh -p sccser` for the driver's constants and install file, and
`tools/toolchain/ctr $W sh /src/tools/toolchain/test-host.sh . -p z85c30` for the chip. No guest was booted for this driver.
