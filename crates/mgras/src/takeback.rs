//! Takes an IMPACT board back for the HAL's STOP screen after a display driver ran. IRIX never pads or abandons a command a crash cut
//! short: it link-resets the board and runs the start-up again (gr4 `hq4-host-interface.md` "Taking the board back", `default-video-bringup.md`).
use cmd_core::{Accounting, Error, Stall, Timeout};
use mgras_defs::hq3::INIT_GIO_CONFIG;
use mgras_defs::mgras::{
    BOARD_CONFIG_AFTER_RESET, BOARD_CONFIG_OFFSET, DCBCTRL_DEV15_VALUE, DCBCTRL_DEV1_VALUE, DCBCTRL_DEV3_VALUE, DCBCTRL_DEV4_VALUE, DCBCTRL_DEV5_VALUE,
    DCBCTRL_DEV6_VALUE, DCBCTRL_DEV7_VALUE, DCBCTRL_DEV8_VALUE, DCBCTRL_DEV9_VALUE, DCBCTRL_EXTRA_A_OFFSET, DCBCTRL_EXTRA_A_VALUE, DCBCTRL_EXTRA_B_OFFSET,
    DCBCTRL_EXTRA_B_VALUE, DCBCTRL_OCTANE_BASE, HQ_BUS_STATUS_OFFSET, HQ_CTX_WORD_OFFSET,
};
use mmio::Io;

use crate::fifo::Fifo;
use crate::layout::Host;
use crate::start::{start_desktop, StartError};
use crate::variant::read_variant;

/// The host-interface configuration word and the value `MgrasReset` stores after the link reset (the 6.5.30 IP27 and IP30 objects).
pub const HQ_CONFIG_OFFSET: u32 = 0x11000;
pub const HQ_CONFIG_AFTER_RESET: u32 = 0x108d;
/// The board's widget control word, which a link reset clears and `MgrasReset` writes back.
const WIDGET_CONTROL_OFFSET: u32 = 0x20;

/// The display-bus control words `MgrasInitDCBctrl` stores, in its order (device `n` at `0x61000 + 8 n`), then the two stores that are no slot's.
pub const DCB_CONTROL: [(u32, u32); 11] = [
    (DCBCTRL_OCTANE_BASE + 8 * 9, DCBCTRL_DEV9_VALUE),
    (DCBCTRL_OCTANE_BASE + 8, DCBCTRL_DEV1_VALUE),
    (DCBCTRL_OCTANE_BASE + 8 * 8, DCBCTRL_DEV8_VALUE),
    (DCBCTRL_OCTANE_BASE + 8 * 5, DCBCTRL_DEV5_VALUE),
    (DCBCTRL_OCTANE_BASE + 8 * 4, DCBCTRL_DEV4_VALUE),
    (DCBCTRL_OCTANE_BASE + 8 * 3, DCBCTRL_DEV3_VALUE),
    (DCBCTRL_OCTANE_BASE + 8 * 6, DCBCTRL_DEV6_VALUE),
    (DCBCTRL_OCTANE_BASE + 8 * 7, DCBCTRL_DEV7_VALUE),
    (DCBCTRL_EXTRA_A_OFFSET, DCBCTRL_EXTRA_A_VALUE),
    (DCBCTRL_EXTRA_B_OFFSET, DCBCTRL_EXTRA_B_VALUE),
    (DCBCTRL_OCTANE_BASE + 8 * 15, DCBCTRL_DEV15_VALUE),
];

/// The Crossbow's link registers: port `n` at `0x100 + 0x40 n`, each read and written as a 32-bit access at the slot's offset 4.
const LINK_BLOCK: u64 = 0x100;
const LINK_STRIDE: u64 = 0x40;
const LINK_CONTROL: u64 = 0x08;
const LINK_STATUS: u64 = 0x10;
const LINK_RESET: u64 = 0x30;
const LINK_ALIVE: u32 = 1 << 31;
/// A little-endian CPU reads a Crossbow register byte-reversed in the model (the Hub's rule; hardware unmeasured).
const XBOW_SWAP: bool = true;

/// Where the host's Crossbow is and which of its ports the board hangs off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TakeBack {
    /// The Crossbow's register block (widget 0's window) where the head's bus reaches it.
    pub xbow: u64,
    /// The board's XIO widget, 8 to 15.
    pub widget: u8,
}

impl TakeBack {
    fn reg(&self, off: u64) -> u64 {
        self.xbow + LINK_BLOCK + LINK_STRIDE * u64::from(self.widget & 7) + off + 4
    }

    /// The kernel's `xbow_reset_link`: save the link control word, write 0 to the reset register, wait for the port to come up, restore.
    fn link_reset<B: Io + Stall>(&self, b: &mut B, fifo: &Fifo) -> Result<(), Error> {
        let control = b.read32(self.reg(LINK_CONTROL));
        b.write32(self.reg(LINK_RESET), 0);
        b.sync();
        let alive = |b: &mut B| {
            let v = b.read32(self.reg(LINK_STATUS));
            ((if XBOW_SWAP { v.swap_bytes() } else { v }) & LINK_ALIVE != 0).then_some(())
        };
        fifo.wait.run(b, alive).map_err(|Timeout| Error::Timeout)?;
        b.write32(self.reg(LINK_CONTROL), control);
        b.sync();
        Ok(())
    }
}

/// Resets the board's link, rewrites what the reset took and starts it for the head's drawing. No video timing is set (the HAL holds
/// none), so a cold real board stays dark; a failed wait marks the board dead.
pub fn take_back<B: Io + Stall>(b: &mut B, fifo: &Fifo, plan: &TakeBack, acct: &mut Accounting) -> Result<(), StartError> {
    if fifo.host != Host::Xio {
        return Err(StartError::Unsupported);
    }
    let (base, lane) = (fifo.base, fifo.lane);
    let at = |off: u32| base + u64::from(off);
    // the board-version words are read before the reset stores overwrite the configuration word
    let engines = read_variant(b, fifo.host, lane, base).map_err(|_| StartError::Unsupported)?.re_count;
    let widget_control = lane.read32(b, at(WIDGET_CONTROL_OFFSET));
    let result = (|| {
        plan.link_reset(b, fifo)?;
        lane.write32(b, at(WIDGET_CONTROL_OFFSET), widget_control);
        for (off, v) in DCB_CONTROL {
            lane.write32(b, at(off), v);
        }
        fifo.wait.run(b, |b| ((((lane.read32(b, at(HQ_BUS_STATUS_OFFSET)) & 0x1f) + 1) >> 1) < 8).then_some(())).map_err(|Timeout| Error::Timeout)?;
        lane.write32(b, at(BOARD_CONFIG_OFFSET), BOARD_CONFIG_AFTER_RESET);
        lane.write32(b, at(HQ_CONFIG_OFFSET), HQ_CONFIG_AFTER_RESET);
        lane.write32(b, at(HQ_CTX_WORD_OFFSET), INIT_GIO_CONFIG);
        b.sync();
        *acct = Accounting::new();
        start_desktop(b, fifo, acct, engines)
    })();
    if result.is_err() {
        acct.dead = 1;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::{Op, Recorder};
    use mmio::Lane;
    use std::vec::Vec;
    use std::vec;

    const BASE: u64 = 0x1b00_0000;
    const XBOW: u64 = 0x1000_0000;
    const PLAN: TakeBack = TakeBack { xbow: XBOW, widget: 11 };
    /// The reset register of port 3 and its status and control words.
    const RESET: u64 = XBOW + 0x100 + 0x40 * 3 + 0x30 + 4;
    const STATUS: u64 = XBOW + 0x100 + 0x40 * 3 + 0x10 + 4;
    const CONTROL: u64 = XBOW + 0x100 + 0x40 * 3 + 0x08 + 4;

    struct Bus(Recorder);

    impl Io for Bus {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            self.0.io_read(pa, bytes)
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            self.0.io_write(pa, bytes, v)
        }
        fn sync(&mut self) {
            self.0.sync()
        }
    }

    impl Stall for Bus {
        fn stall_us(&mut self, us: u32) {
            self.0.now_ns += u64::from(us) * 1000;
        }
    }

    /// A one-engine board whose waits are all satisfied and whose port comes back up after a reset.
    fn board() -> Bus {
        let mut r = Recorder::new();
        r.regs.insert(STATUS, u64::from(LINK_ALIVE.swap_bytes()));
        r.regs.insert(CONTROL, 0x1234_5678);
        r.regs.insert(BASE + 0x20, 0x32f);
        r.regs.insert(BASE + 0x11020, 0x1008_0000);
        r.regs.insert(BASE + 0x72488, 0x20 << 24);
        Bus(r)
    }

    fn writes(b: &Bus) -> Vec<(u64, u8, u64)> {
        b.0.io_writes()
    }

    fn run(b: &mut Bus) -> (Result<(), StartError>, Accounting) {
        let mut acct = Accounting::new();
        acct.owed = 3;
        let r = take_back(b, &Fifo::new(BASE, Lane::Through), &PLAN, &mut acct);
        (r, acct)
    }

    #[test]
    fn the_link_is_reset_first_and_the_reset_words_follow_in_the_kernels_order() {
        let mut b = board();
        assert_eq!(run(&mut b).0, Ok(()));
        let w = writes(&b);
        let wr = |pa: u64, v: u64| (pa, 4u8, v);
        let mut want = vec![wr(RESET, 0), wr(CONTROL, 0x1234_5678), wr(BASE + 0x20, 0x32f)];
        want.extend(DCB_CONTROL.iter().map(|&(o, v)| wr(BASE + u64::from(o), u64::from(v))));
        want.extend([wr(BASE + 0x72408, 0x4000_0000), wr(BASE + 0x11000, 0x108d), wr(BASE + 0x11008, 0x765b_900f)]);
        assert_eq!(w[..want.len()], want[..]);
        // the set-up that follows starts with the FIFO thresholds
        assert_eq!(w[want.len()], (BASE + 0x40000, 4, 0x47));
    }

    #[test]
    fn the_command_a_driver_left_open_is_forgotten_and_the_head_may_draw_again() {
        let mut b = board();
        let (r, acct) = run(&mut b);
        assert_eq!(r, Ok(()));
        assert!(!acct.is_open() && !acct.is_dead());
    }

    #[test]
    fn a_port_that_never_comes_back_up_stops_the_take_back_before_any_board_store() {
        let mut b = board();
        b.0.regs.insert(STATUS, 0);
        let (r, acct) = run(&mut b);
        assert_eq!(r, Err(StartError::Board(Error::Timeout)));
        assert!(acct.is_dead());
        assert_eq!(writes(&b), [(RESET, 4, 0)]);
    }

    #[test]
    fn a_bus_that_never_settles_stops_the_take_back_before_the_reset_stores() {
        let mut b = board();
        b.0.regs.insert(BASE + 0x20100, 0x1f);
        let (r, acct) = run(&mut b);
        assert_eq!(r, Err(StartError::Board(Error::Timeout)));
        assert!(acct.is_dead());
        assert!(!writes(&b).iter().any(|w| w.0 == BASE + 0x72408));
    }

    #[test]
    fn the_board_version_is_read_before_the_configuration_word_is_overwritten() {
        let mut b = board();
        assert_eq!(run(&mut b).0, Ok(()));
        let ops = &b.0.ops;
        let read = ops.iter().position(|o| matches!(o, Op::IoRead { pa, .. } if *pa == BASE + 0x72408)).unwrap();
        let wrote = ops.iter().position(|o| matches!(o, Op::IoWrite { pa, .. } if *pa == BASE + 0x72408)).unwrap();
        assert!(read < wrote);
    }

    #[test]
    fn an_indigo2_board_is_refused_before_anything_is_stored() {
        let mut b = board();
        let mut acct = Accounting::new();
        let r = take_back(&mut b, &Fifo::for_host(Host::Gio, BASE, Lane::Through), &PLAN, &mut acct);
        assert_eq!(r, Err(StartError::Unsupported));
        assert!(writes(&b).is_empty());
    }
}
