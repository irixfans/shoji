# ds1386

The Dallas DS1386 real-time clock on the Indy's HPC3 byte bus, at `RTC` (`0x1fbe0000`). It has one
register per word, four bytes apart.

- `read_time` freezes the user copy while it reads. It returns `None` for a bad BCD digit, which is
  what a dead battery reads as.
- `write_time` sets 24-hour time and the weekday and leaves the clock running.
- `seconds` reads the seconds register alone, for a tick log.

The year register holds two BCD digits counted from 1940, so it covers 1940 to 2039. The PROM's
offset was observed in the iris model. Unknown on hardware.

## Hardware

The Indy (IP24), through the Indy HAL's `HalQueryRealTimeClock` and `HalSetRealTimeClock` and the
`ip22hw` platform. The crate's comment names the DS1286 for the Indigo2, which has the same registers.
That is not checked here.

## Sources

The register layout is from the DS1386 datasheet, as the crate comment cites. It was not re-checked for
this README. The year offset is observed in iris, not on hardware.

## Build and test

`tools/build host-tests`. The tests in `crates/ip22hw` (`tests_ds1386.rs`) run the read and write on the
recorder.

Design: [windy section 4.8](../../docs/designs/windy-nt-platform.md#4-8-restart-rtc-and-nvram). Notebook:
[windy, 2026-11-24](../../docs/notebooks/windy.md#2026-11-24).
