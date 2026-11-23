//! Bus errors (design 4.1 step 3): the MC latches the CPU and GIO error address and status; the
//! HAL reads and clears them. A probe of a chip that may be absent (SCSI channel 1 on an Indy)
//! turns the error into "not there" instead of a bug check.
use ip22hw::hw::Hw;
use ip22hw::mc::{self, BusError};

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A probe expected it: the access found nothing.
    Probed,
    /// Nobody expected it.
    Fatal(BusError),
}

#[derive(Default)]
pub struct Probe {
    active: bool,
    hit: bool,
}

impl Probe {
    pub const fn new() -> Probe {
        Probe { active: false, hit: false }
    }

    pub fn begin(&mut self) {
        self.active = true;
        self.hit = false;
    }

    /// Ends the probe; true when a bus error answered it.
    pub fn end(&mut self) -> bool {
        self.active = false;
        self.hit
    }
}

pub fn bus_error<H: Hw>(h: &mut H, p: &mut Probe) -> Outcome {
    let e = mc::read_bus_error(h);
    mc::clear_bus_error(h);
    if p.active {
        p.hit = true;
        Outcome::Probed
    } else {
        Outcome::Fatal(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ip22hw::map::MC;
    use ip22hw::rec::Recorder;

    #[test]
    fn an_unexpected_bus_error_reports_what_the_mc_latched_and_clears_it() {
        let mut r = Recorder::new();
        r.set(32, MC + 0xe0, 0x1fb9_0000);
        r.set(32, MC + 0xe8, 0x40);
        let mut p = Probe::new();
        let Outcome::Fatal(e) = bus_error(&mut r, &mut p) else { panic!() };
        assert_eq!((e.cpu_addr, e.cpu_status), (0x1fb9_0000, 0x40));
        assert_eq!(r.writes32(), [(MC + 0xe8, 0), (MC + 0xf8, 0)]);
    }

    #[test]
    fn a_probed_access_that_faults_is_skipped_and_reported() {
        let mut r = Recorder::new();
        let mut p = Probe::new();
        p.begin();
        assert_eq!(bus_error(&mut r, &mut p), Outcome::Probed);
        assert!(p.end());
        p.begin();
        assert!(!p.end(), "a probe that found the chip reports no error");
        assert!(matches!(bus_error(&mut r, &mut p), Outcome::Fatal(_)));
    }
}
