use super::*;
use std::vec::Vec;

/// An EHCI register window: HCIVERSION/CAPLENGTH at 0, operational registers at `len`. Writes to USBCMD
/// halt the controller when RS drops, as the specification has it; `sticky` models a CONFIGFLAG that
/// ignores writes.
struct Sim {
    cap: u32,
    cmd: u32,
    sts: u32,
    cf: u32,
    sticky: bool,
    never_halts: bool,
    log: Vec<(u32, u32)>,
}

impl Sim {
    fn new(cf: u32, running: bool) -> Sim {
        Sim {
            cap: 0x0095_0000 | 0x20,
            cmd: running as u32,
            sts: if running { 0 } else { STS_HALT },
            cf,
            sticky: false,
            never_halts: false,
            log: Vec::new(),
        }
    }
}

impl Block for Sim {
    fn read8(&mut self, _: u32) -> u8 {
        unreachable!()
    }
    fn write8(&mut self, _: u32, _: u8) {
        unreachable!()
    }
    fn read32(&mut self, off: u32) -> u32 {
        match off {
            0 => self.cap,
            o if o == (self.cap & 0xff) + USBCMD => self.cmd,
            o if o == (self.cap & 0xff) + USBSTS => self.sts,
            o if o == (self.cap & 0xff) + CONFIGFLAG => self.cf,
            _ => panic!("read of {off:#x}"),
        }
    }
    fn write32(&mut self, off: u32, v: u32) {
        self.log.push((off, v));
        let len = self.cap & 0xff;
        match off {
            o if o == len + USBCMD => {
                self.cmd = v;
                if v & CMD_RUN == 0 && !self.never_halts {
                    self.sts |= STS_HALT;
                }
            }
            o if o == len + CONFIGFLAG => {
                if !self.sticky {
                    self.cf = v;
                }
            }
            _ => panic!("write of {off:#x}"),
        }
    }
    fn sync(&mut self) {}
    fn stall_us(&mut self, _: u32) {}
}

#[test]
fn a_set_configure_flag_is_cleared_so_the_companions_own_the_ports() {
    let mut s = Sim::new(1, false);
    assert_eq!(release_ports(&mut s), Release::Cleared);
    assert_eq!(s.cf, 0);
    // the operational block is at CAPLENGTH, not at 0x40 of the window
    assert_eq!(s.log, [(0x20 + CONFIGFLAG, 0)]);
}

#[test]
fn a_clear_configure_flag_is_left_alone() {
    let mut s = Sim::new(0, false);
    assert_eq!(release_ports(&mut s), Release::AlreadyClear);
    assert!(s.log.is_empty());
}

#[test]
fn a_running_controller_is_stopped_before_it_gives_up_the_ports() {
    let mut s = Sim::new(1, true);
    assert_eq!(release_ports(&mut s), Release::Cleared);
    assert_eq!(s.cmd & CMD_RUN, 0);
    assert_eq!(s.log, [(0x20 + USBCMD, 0), (0x20 + CONFIGFLAG, 0)]);
}

#[test]
fn a_controller_that_will_not_halt_still_loses_the_flag() {
    let mut s = Sim::new(1, true);
    s.never_halts = true;
    assert_eq!(release_ports(&mut s), Release::Cleared);
    assert_eq!(s.cf, 0);
}

#[test]
fn a_flag_that_stays_set_is_reported() {
    let mut s = Sim::new(1, false);
    s.sticky = true;
    assert_eq!(release_ports(&mut s), Release::Stuck);
}

#[test]
fn a_window_that_is_not_an_ehci_is_not_written() {
    for cap in [0xffff_ffff, 0x0000_0020, 0x0095_0004] {
        let mut s = Sim::new(1, false);
        s.cap = cap;
        assert_eq!(release_ports(&mut s), Release::NotEhci, "{cap:#x}");
        assert!(s.log.is_empty());
    }
}
