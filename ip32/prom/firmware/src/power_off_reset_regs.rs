//! The real-time clock bytes the power-off path writes. Register `n` sits at `ISA_WINDOW + n * ISA_REG_STRIDE`.

/// Alarm registers the off command loads, in BCD: minutes, hours and (bank 1) the date.
pub const RTC_MINUTES_ALARM: u32 = 0x03;
pub const RTC_HOURS_ALARM: u32 = 0x05;
pub const RTC_DATE_ALARM: u32 = 0x49;

/// Register A: divider bits 6:4. Clearing bit 6 and setting bit 5 leaves the oscillator on; bit 4 selects bank 1.
pub const RTC_A_DV2: u8 = 0x40;
pub const RTC_A_DV1: u8 = 0x20;
pub const RTC_A_BANK: u8 = 0x10;

/// Extended control (`ISA_REG_B`, bank 1): bit 0 is the kickstart flag, bit 1 the wake-up flag (either set keeps the
/// supply on), bit 3 puts the power pin in its high-impedance state, which drops the supply.
pub const XCTRL_A_FLAGS: u8 = 0x03;
pub const XCTRL_A_POWER_OFF: u8 = 0x08;

/// Extended enables (`ISA_REG_C`, bank 1): kickstart, wake-up alarm and auxiliary battery.
pub const XCTRL_B_KICKSTART: u8 = 0x01;
pub const XCTRL_B_WAKE_UP: u8 = 0x02;
pub const XCTRL_B_AUX_BATTERY: u8 = 0x80;

/// How long the power-off path waits for the supply to drop, and between polls of the flags, in microseconds.
pub const POWER_WAIT_US: u32 = 1_000_000;
/// The off command's settling delay before it touches the clock.
pub const OFF_SETTLE_US: u32 = 10_000;
