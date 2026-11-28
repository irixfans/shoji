//! The front-panel power request: the console wait loops poll the RTC's
//! status through the MACE ISA window and power off when it is set. The RTC's
//! extended-control set-up that arms it is `start::isa_setup`.

use crate::regs::{ISA_REG_A, ISA_REG_B, ISA_REG_STRIDE, ISA_WINDOW};

/// Register C of the RTC; bit 7 is its interrupt request flag.
const ISA_REG_STATUS: u32 = 0x0c;
const STATUS_REQUEST: u8 = 0x80;
/// Register A bit 4 selects the bank holding the extended-control registers.
const BANK_SELECT: u8 = 0x10;
/// Extended-control A bits 1:0 hold the power-key flags; bit 0 is the one
/// that asks for power off.
const POWER_FLAGS: u8 = 0x03;
const POWER_KEY: u8 = 0x01;

fn isa_reg(n: u32) -> u32 {
    ISA_WINDOW + n * ISA_REG_STRIDE
}

/// Empty routine the configuration build calls.
pub fn noop_init_hook() {}

/// When the ISA set-up has run and the RTC reports a request: switch to the
/// extended bank, read and clear the flags, switch back, and power off if the
/// power-key flag was set.
pub fn poll_power_request() {
    if ext::isa_ready() == 0 {
        return;
    }
    if ext::r8(isa_reg(ISA_REG_STATUS)) & STATUS_REQUEST == 0 {
        return;
    }
    let a = isa_reg(ISA_REG_A);
    ext::w8(a, ext::r8(a) | BANK_SELECT);
    ext::io_sync_stub();
    let flags = ext::r8(isa_reg(ISA_REG_B));
    ext::w8(isa_reg(ISA_REG_B), ext::r8(isa_reg(ISA_REG_B)) & !POWER_FLAGS);
    ext::w8(a, ext::r8(a) & !BANK_SELECT);
    ext::io_sync_stub();
    if flags & POWER_KEY != 0 {
        ext::power_off(0);
    }
}

#[cfg(not(test))]
mod ext {
    pub use crate::hw::{r8, w8};
    pub use crate::hw_primitives::io_sync_stub;
    pub use crate::power_off_reset::power_off;

    pub fn isa_ready() -> u32 {
        *crate::start::ISA_READY.get()
    }
}

#[cfg(test)]
mod ext {
    use std::cell::RefCell;

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Ev {
        R(u32),
        W(u32, u8),
        Sync,
        PowerOff,
    }

    #[derive(Default)]
    pub struct Rtc {
        pub ready: u32,
        pub regs: std::collections::HashMap<u32, u8>,
        pub log: Vec<Ev>,
    }

    thread_local!(pub static RTC: RefCell<Rtc> = RefCell::new(Rtc::default()));

    pub fn isa_ready() -> u32 {
        RTC.with(|r| r.borrow().ready)
    }
    pub fn r8(a: u32) -> u8 {
        RTC.with(|r| {
            let mut r = r.borrow_mut();
            r.log.push(Ev::R(a));
            r.regs.get(&a).copied().unwrap_or(0)
        })
    }
    pub fn w8(a: u32, v: u8) {
        RTC.with(|r| {
            let mut r = r.borrow_mut();
            r.log.push(Ev::W(a, v));
            r.regs.insert(a, v);
        })
    }
    pub fn io_sync_stub() {
        RTC.with(|r| r.borrow_mut().log.push(Ev::Sync));
    }
    pub fn power_off(_arg: u32) {
        RTC.with(|r| r.borrow_mut().log.push(Ev::PowerOff));
    }
}

#[cfg(test)]
mod tests {
    use super::ext::*;
    use super::*;

    const STATUS: u32 = 0xbf3a0c07;
    const REG_A: u32 = 0xbf3a0a07;
    const REG_4A: u32 = 0xbf3a4a07;

    fn rtc(ready: u32, regs: &[(u32, u8)]) {
        RTC.with(|r| {
            *r.borrow_mut() = Rtc { ready, regs: regs.iter().copied().collect(), ..Rtc::default() }
        });
    }

    fn log() -> Vec<Ev> {
        RTC.with(|r| r.borrow().log.clone())
    }

    #[test]
    fn nothing_is_touched_before_the_isa_set_up() {
        rtc(0, &[(STATUS, 0x80)]);
        poll_power_request();
        assert!(log().is_empty());
    }

    #[test]
    fn an_idle_status_costs_one_read() {
        rtc(1, &[(STATUS, 0x10)]);
        poll_power_request();
        assert_eq!(log(), [Ev::R(STATUS)]);
    }

    #[test]
    fn a_power_key_flag_clears_both_flags_and_powers_off() {
        rtc(1, &[(STATUS, 0x80), (REG_A, 0x20), (REG_4A, 0x81)]);
        poll_power_request();
        assert_eq!(
            log(),
            [
                Ev::R(STATUS),
                Ev::R(REG_A),
                Ev::W(REG_A, 0x30),
                Ev::Sync,
                Ev::R(REG_4A),
                Ev::R(REG_4A),
                Ev::W(REG_4A, 0x80),
                Ev::R(REG_A),
                Ev::W(REG_A, 0x20),
                Ev::Sync,
                Ev::PowerOff,
            ]
        );
    }

    #[test]
    fn another_flag_is_cleared_without_powering_off() {
        rtc(1, &[(STATUS, 0x80), (REG_4A, 0x02)]);
        poll_power_request();
        assert!(!log().contains(&Ev::PowerOff));
    }
}
