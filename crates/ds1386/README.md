# ds1386

The Dallas DS1386 real-time clock on the Indy's HPC3 byte bus, at `RTC` (`0x1fbe0000`). It has one
register per word, four bytes apart.

- `read_time` freezes the user copy while it reads. It returns `None` for a bad BCD digit, which is
  what a dead battery reads as.
- `write_time` sets 24-hour time and the weekday and leaves the clock running.
- `seconds` reads the seconds register alone, for a tick log.

The year register holds `year - 1940` in two BCD digits, as the PROM and IRIX write it. Reading
follows IRIX: a byte below 45 counts from 1970 (the miniroot's base), anything else from 1940. Only
1985 to 2039 round-trip, so `write_time` refuses other years.

## Hardware

The Indy (IP24), through the Indy HAL's `HalQueryRealTimeClock` and `HalSetRealTimeClock` and the
`ip22hw` platform. The crate's comment names the DS1286 for the Indigo2, which has the same registers.
That is not checked here.

## Sources

The register layout is from the DS1386 datasheet, as the crate comment cites. It was not re-checked for
this README. The year rule is chips `devices/ds1286/README.md` (IRIX 6.5.22 `rtodc`/`wtodc`, PROM 5.3
Rev E), established from the binaries.

## Build and test

`tools/build host-tests`. The tests in `crates/ip22hw` (`tests_ds1386.rs`) run the read and write on the
recorder.

Design: [windy section 4.8](../../docs/designs/windy-nt-platform.md#4-8-restart-rtc-and-nvram). Notebook:
[windy, 2026-11-24](../../docs/notebooks/windy.md#2026-11-24).
