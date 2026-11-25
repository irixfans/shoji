# m48t35

The ST M48T35 timekeeper. Its clock is the top eight bytes of its 32 KiB, read and written as BCD
bytes. `read_time` freezes the registers while it reads and returns `None` when no valid date is
there (a dead battery reads zeros). `write_time` freezes the registers while it writes and leaves the
oscillator running.

The year has two digits and no century byte. 70 to 99 are 19xx and 0 to 69 are 20xx. The PROM's own
rule is unknown.

## Hardware

The Origin 200 and 2000 (IP27) and the Origin 300 (IP35). The part sits on the IOC3 byte bus. The [origint HAL](../../origint/hal/src/rtc.rs), the [IP35 HAL](../../ip35/hal/src/rtc.rs)
and the ARC stage front-ends read it through this crate.

## Sources

The part and its window are established from the chips repository and its prom-environment note, as
the crate comment cites. The register layout is a software expectation. We have not checked it against
the ST datasheet for this README.

## Build and test

`tools/build host-tests`. The tests cover BCD, the year pivot, a read with the registers frozen, a dead
battery, and a write that round-trips.

Design: [origint section 4.10](../../docs/designs/origint-nt-platform.md#4-10-restart-rtc-environment-and-console).
Notebook: [origint, 2026-11-24](../../docs/notebooks/origint.md#2026-11-24).
