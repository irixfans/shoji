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

**Clock.** The baud time constant needs the SCC's input clock. The driver reads the IOC2 clock select (DMA_SEL, bits 5:4,
`0x1fbd9868`) once at load and takes 10 MHz or 6.67 MHz from it. The external setting is refused (the load fails): its
frequency is unknown. A rate the generator cannot make within 3% is refused with an invalid-parameter status, so at 10 MHz
115200 and 57600 do not work and 9600, 19200 and 38400 do. The load-time loopback test reports `loopback skipped, rate not
supported` for 115200 rather than passing at a rate it never set.

**Polled, and that loses data.** The core polls every 10 ms and the SCC holds three received characters, so a receive burst of
more than three characters inside one poll interval is lost, which at 9600 baud is any sustained input. Output is paced one
character at a time and keeps up. The fix is an interrupt-driven receive path, which needs the tree to list the SCC's vector;
the current trees list no serial node at all.

**Install.** [`oemsetup.inf`](oemsetup.inf) is the setupapi form run from `cmdlines.txt`: `rundll32 setupapi,InstallHinfSection
DefaultInstall 128 <path>\oemsetup.inf` copies `sccser.sys` to `system32\drivers` and makes the service
(the same shape as `tools/ntsetup/probes/tree-svc-addservice`, observed to load at boot). The `DisableStockSerial` section
sets `Services\Serial\Start = 4`; it is not part of `DefaultInstall` and is for probe D's outcome.

**Unknown, and not guessed.** The SCC's real clock on an Indy (the IOC specification's 10 MHz default against the 3.672 MHz
Linux and the Indigo's code use); whether the HAL reports the UART ranges and sets `KdComPortInUse`; the register reset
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
