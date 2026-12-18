# m48t35

The ST M48T35 timekeeper. Its clock is the top eight bytes of its 32 KiB, read and written as BCD
bytes. `read_time` freezes the registers while it reads and returns `None` when no valid date is
there (a dead battery reads zeros). `write_time` freezes the registers while it writes and leaves the
oscillator running.

The year has two digits and no century byte. `read_time` takes 70 to 99 as 19xx and 0 to 69 as 20xx (the PROM's own
rule is unknown); `read_time_with` and `write_time_with` count cell years from a base instead (`Years::Base`: 1970 on the
IP27 machines, 1968 on the IP35 ones, as the model's cell shows).

`Years::leap_cycle` is IRIX's marker for a date written to an IP27 part (1 or 2, kept at NVRAM `0x3883` under the table's checksum): the 1970 base is not a
leap year, so the part's four-year leap rule runs a day ahead of the calendar from March of a cell 2 mod 4 until February of the next cell 0 mod 4 (chips
`platforms/ip27/prom-environment.md`, established from the IRIX 6.5.7 source; the model does not run that rule).

QEMU's model puts each byte register at the address XOR 3 once the Bridge or XBridge is in little-endian system mode, as it does
the IOC3's UARTs. `Lanes` wraps a bus so that the register functions can name registers by offset; the HALs and ARC stages that
read the chip pass it the XOR (3 for the model). Whether the hardware does this is unknown.

## Hardware

The Origin 200 and 2000 (IP27) and the Origin 300 (IP35). The part sits on the IOC3 byte bus. The [origint HAL](../../ip27/hal/src/rtc.rs), the [IP35 HAL](../../ip35/hal/src/rtc.rs)
and the ARC stage front-ends read it through this crate.

## Sources

The part and its window are established from the chips repository and its prom-environment note, as
the crate comment cites. The register layout is a software expectation. We have not checked it against
the ST datasheet for this README.

## Build and test

`tools/build host-tests`. The tests cover BCD, the year pivot and base, the leap-cycle marker, a read with the registers frozen, a read through `Lanes`, a dead
battery, and a write that round-trips.

Design: [origint section 4.10](../../docs/designs/origint-nt-platform.md#4-10-restart-rtc-environment-and-console).
Notebook: [origint, 2026-11-24](../../docs/notebooks/origint.md#2026-11-24).
