# z85c30

The Zilog 85C30 SCC as the Indy (IP24) and Indigo2 (IP22) IOC2 carries it (a VTI 85CX30). Register access
through the pointer protocol, channel setup, the baud rate time constant, polled byte transmit and receive with
RR1 errors, modem lines and RR3 interrupt status, over any `mmio::Io`. `sim` is a simulated chip for host tests,
behind the `sim` feature for the drivers that use this crate.

**Addresses.** Command and data ports are one byte per word at `0x1fbd9830` (B command), `0x34` (B data),
`0x38` (A command) and `0x3c` (A data); every access is a byte access. Address bit 1 selects the channel and
bit 0 command or data (IOC specification 4.1, established). Channel B is the PROM console (windy design 5.4,
inferred).

**COM view.** `com::Com` presents a channel to a polled NT serial driver that is written for a 16550: `line_status`
folds RR0 and RR1 into the 16550's line status bits (the error bits are those of the character at the head of the
FIFO, cleared by the next `get`), `modem_status` maps CTS and DCD, `set_modem_control` maps DTR, RTS and loopback
(WR14 bit 4), `divisor` is the time constant, and `line_control` packs NT's stop, parity and word length. The
transmit buffer holds one character, so `put` follows a `LSR_THR_EMPTY` reading. A rate the generator cannot make
within 3% is refused (`divisor`): at 10 MHz that is 115200 and 57600. Mark and space parity are refused, the SCC
has no mode for them. DSR and the ring indicator read clear: unknown whether the Indy wires them.

**IOC2 ports.** `ioc2` makes the chip a driver's two COM ports: port 0 is channel B and port 1 channel A, each with a `Com` kept
in a static (written by `ioc2::init` once the clock is known, used under the caller's per-port lock), and free functions in
the shape a serial core calls. A window is addressed from channel B's command port, so the clock select is at +0x38.

**Time constant.** `(PCLK + 16 baud) / (32 baud) - 2` at the x16 clock, the form the Indigo PROM and IRIX use
(chips `devices/z85c30/registers.toml`, wr12).

**Clock.** The baud input is 3.672 MHz (`RTXC_INDIGO_HZ`): the Indigo PROM, IRIX and Linux's IP22 driver all compute
their time constants from it. They write WR11 `0x50` and WR14 `1`, which leaves the generator-source bit (WR14 bit 1)
clear, so the generator takes RTxC and not PCLK (inferred from the bit's name in the data sheet and Linux; nothing was
measured). The IOC specification's DMA_SEL (4.6, bits 5:4) moves PCLK only, so the driver does not read it. `Port`
takes the frequency from its caller; `ioc2_pclk_hz` still turns a DMA_SEL value into a PCLK frequency and returns
`None` for the external clock.

**Also unknown.** Every register's reset value (the data sheet has no table), the smallest legal time constant,
and the baud generator's source for a board that wires PCLK. WR7' and RR14 (extended read) are inferred in the RE pages and
are not used.

**Sources.** IOC specification (`irix-artifacts:bukosek.si/sgi-indy/indy-public-specs-20260819-ioc.pdf`, sections
2.1, 4.1, 4.6, 6); chips `devices/z85c30/` and `platforms/ip20/serial.md` at `e6d0131f`; Linux
`drivers/tty/serial/ip22zilog.c` (clock constant only).

**Test.**

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p z85c30
```
