//! The bring-up build's output (`selftest` feature): one line per clock tick, carrying the RTC's
//! seconds so a log shows ticks per RTC second, and one per interrupt a test handler receives.
use crate::banner::Line;
use core::fmt::Write;

/// Sources the test connects handlers to: SCSI 0, Ethernet (local 0), panel, AC fail (local 1), keyboard (mappable).
pub const VECTORS: [u8; 5] = [0x21, 0x23, 0x29, 0x2d, 0x34];
/// Events the test waits for: one per vector and one spurious 8254 interrupt.
pub const EXPECTED: u32 = VECTORS.len() as u32 + 1;

pub fn tick_line(rtc_second: Option<u8>) -> Line {
    let mut l = Line::new();
    let _ = match rtc_second {
        Some(s) => write!(l, "tick {s}\r\n"),
        None => write!(l, "tick ?\r\n"),
    };
    l
}

pub fn irq_line(vector: u8, irql: u8) -> Line {
    let mut l = Line::new();
    let _ = write!(l, "irq vector {vector:#x} irql {irql}\r\n");
    l
}

pub fn spurious_line(timers: u32) -> Line {
    let mut l = Line::new();
    let _ = write!(l, "irq 8254 spurious, total {timers}\r\n");
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(l: &Line) -> &str {
        core::str::from_utf8(l.bytes()).unwrap()
    }

    #[test]
    fn the_log_lines_name_the_rtc_second_the_vector_and_the_irql() {
        assert_eq!(text(&tick_line(Some(7))), "tick 7\r\n");
        assert_eq!(text(&tick_line(None)), "tick ?\r\n");
        assert_eq!(text(&irq_line(0x29, 4)), "irq vector 0x29 irql 4\r\n");
        assert_eq!(text(&spurious_line(1)), "irq 8254 spurious, total 1\r\n");
    }
}
