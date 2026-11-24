//! Hard reset, soft reset, power-off through the real-time clock, and the off command that sets a wake-up alarm first.

use crate::power_off_reset_regs::*;
use crate::regs::{ISA_REG_A, ISA_REG_B, ISA_REG_C, ISA_REG_STRIDE, ISA_WINDOW};

// 0x81049774, 0x8104979c, 0x810497c8 and 0x81051b50
pub const MSG_HARD_RESET_FAILED: &[u8] = b"cpu_harreset: Can not reset the system\n\0";
pub const MSG_SOFT_RESET_FAILED: &[u8] = b"cpu_softreset: Can not reset the system\n\0";
pub const MSG_POWER_STAYED_ON: &[u8] = b" *** Power supply did not shut down ***\n\0";
pub const MSG_SETTING_ALARM: &[u8] = b"Setting alarm to %d %d %d\n\0";

fn isa_reg(n: u32) -> u32 {
    ISA_WINDOW + n * ISA_REG_STRIDE
}

/// 0x81002e24: ask CRIME for a hard reset. The request does not return; the panic is stock's, for a reset that did.
pub fn cpu_harreset() {
    ext::hard_reset_request();
    ext::panic(MSG_HARD_RESET_FAILED);
}

/// 0x81002e50: as `cpu_harreset` for the soft reset.
pub fn cpu_softreset() {
    ext::soft_reset_request();
    ext::panic(MSG_SOFT_RESET_FAILED);
}

/// 0x81002f60: drop the supply through the clock chip, over and over. `wake` is 0 for a plain power-off and non-zero
/// when a wake-up alarm is set, which also enables the wake-up interrupt.
pub fn power_off(wake: u32) -> ! {
    let a = ext::r8(isa_reg(ISA_REG_A));
    let idle = a & !RTC_A_DV2 | RTC_A_DV1;
    loop {
        power_off_pass(wake, idle);
    }
}

fn power_off_pass(wake: u32, idle: u8) {
    ext::w8(isa_reg(ISA_REG_A), idle | RTC_A_BANK);
    ext::io_sync_stub();
    let enables = isa_reg(ISA_REG_C);
    if wake == 0 {
        ext::w8(enables, ext::r8(enables) & !XCTRL_B_WAKE_UP);
        ext::w8(enables, ext::r8(enables) | XCTRL_B_AUX_BATTERY | XCTRL_B_KICKSTART);
    } else {
        ext::w8(enables, ext::r8(enables) | XCTRL_B_AUX_BATTERY | XCTRL_B_WAKE_UP | XCTRL_B_KICKSTART);
    }
    let control = isa_reg(ISA_REG_B);
    loop {
        ext::w8(control, ext::r8(control) & !XCTRL_A_FLAGS);
        ext::io_sync_stub();
        ext::delay_us(POWER_WAIT_US);
        if ext::r8(control) & XCTRL_A_FLAGS == 0 {
            break;
        }
    }
    if ext::panel_present() != 0 {
        ext::expander_all_high(ext::gbe_base());
    }
    ext::w8(control, ext::r8(control) | XCTRL_A_POWER_OFF);
    ext::w8(isa_reg(ISA_REG_A), idle);
    ext::io_sync_stub();
    ext::delay_us(POWER_WAIT_US);
    ext::printf0(MSG_POWER_STAYED_ON);
    ext::delay_us(POWER_WAIT_US);
}

/// The two digits of `v` as BCD, truncated to a byte like the clock register it goes to.
fn bcd(v: i32) -> u8 {
    ((v / 10) << 4 | (v % 10)) as u8
}

/// 0x81032c40: `off` powers off at once; `off TIME` (a date-time text) or `off DAY HOUR MINUTE` first sets the
/// wake-up alarm and prints it. Any other argument count returns -1, as does a time the parser refuses.
pub fn off_command(argc: u32, argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    off(argc, |i| unsafe { *argv.add(i) } as usize as u32)
}

pub(crate) fn off(argc: u32, arg: impl Fn(usize) -> u32) -> u32 {
    ext::delay_us(OFF_SETTLE_US);
    if argc == 1 {
        power_off(0);
    }
    let (day, hour, minute) = if argc == 2 {
        // The parser fills year, month, day, hour, minute and second, one halfword each.
        let mut when = [0u16; 7];
        if ext::parse_time(&mut when, arg(1)) < 0 {
            return u32::MAX;
        }
        (u32::from(when[2]), u32::from(when[3]), u32::from(when[4]))
    } else if argc == 4 {
        (ext::atoi(arg(1)), ext::atoi(arg(2)), ext::atoi(arg(3)))
    } else {
        return u32::MAX;
    };
    ext::printf3(MSG_SETTING_ALARM, day, hour, minute);
    ext::w8(isa_reg(RTC_HOURS_ALARM), bcd(hour as i32));
    ext::w8(isa_reg(RTC_MINUTES_ALARM), bcd(minute as i32));
    ext::w8(isa_reg(RTC_DATE_ALARM), bcd(day as i32));
    ext::io_sync_stub();
    power_off(1)
}

#[cfg(not(test))]
mod ext {
    pub use crate::hw::{r8, w8};
    pub use crate::hw_primitives::{delay_us, io_sync_stub};

    // CRIME's control word takes 0x400 for the soft reset and 0x800 for the hard one; the routine then flips the
    // lamps for ever.
    pub fn hard_reset_request() {
        crate::hw_primitives::blink_error_forever_b()
    }
    pub fn soft_reset_request() {
        crate::hw_primitives::blink_error_forever_a()
    }
    pub fn panic(fmt: &'static [u8]) {
        crate::panic_libsc_misc::panic(fmt.as_ptr(), &[]);
    }
    pub fn printf0(fmt: &'static [u8]) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr()) };
    }
    pub fn printf3(fmt: &'static [u8], a: u32, b: u32, c: u32) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr(), a, b, c) };
    }
    pub fn panel_present() -> u32 {
        *crate::gbe_display::PANEL_PRESENT.get()
    }
    pub fn gbe_base() -> u32 {
        *crate::gbe_display::GBE_PTR.get()
    }
    pub fn expander_all_high(base: u32) {
        crate::crime_i2c::expander_all_high(base);
    }
    pub fn parse_time(out: &mut [u16; 7], text: u32) -> i32 {
        crate::date_time::date_time_fn_00e430(out.as_mut_ptr() as usize as u32, text, 0, 0) as i32
    }
    pub fn atoi(text: u32) -> u32 {
        crate::libc_strtol::atoi_hex_or_dec(text as usize as *const u8)
    }
}

#[cfg(test)]
mod ext {
    pub use crate::power_off_reset_tests::world::*;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bcd_packs_two_digits_into_a_byte() {
        assert_eq!(bcd(0), 0x00);
        assert_eq!(bcd(9), 0x09);
        assert_eq!(bcd(10), 0x10);
        assert_eq!(bcd(59), 0x59);
        assert_eq!(bcd(123), 0xc3);
        assert_eq!(bcd(-5), 0xfb);
    }
}
