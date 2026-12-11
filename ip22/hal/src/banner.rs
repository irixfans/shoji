//! The one line the HAL prints on serial channel B when phase 0 ends (design 4.1 step 5).
use core::fmt::{self, Write};
use ioc2::ioc::Board;

pub struct Info {
    pub board: Board,
    pub mc_rev: u32,
    pub ioc_chip_rev: u8,
    pub ioc_board_rev: u8,
    pub cpu: &'static str,
    pub count_hz: u32,
    /// The MC refresh counter's measurement of Count, when it disagrees with the 8254's.
    pub disagrees: Option<u32>,
}

pub struct Line {
    buf: [u8; 200],
    len: usize,
}

impl Write for Line {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let n = s.len().min(self.buf.len() - self.len);
        self.buf[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        if n == s.len() { Ok(()) } else { Err(fmt::Error) }
    }
}

impl Line {
    pub const fn new() -> Line {
        Line { buf: [0; 200], len: 0 }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

/// The HAL's name on this board: the banner's first words, and the name winmsd shows.
pub fn name(board: Board) -> &'static str {
    match board {
        Board::Indy => "Windy HAL (IP24 Indy)",
        Board::Indigo2 => "Windigo2 HAL (IP22 Indigo2)",
    }
}

pub fn format(i: &Info) -> Line {
    let mut l = Line::new();
    let _ = write!(
        l,
        "{}: MC rev {}, IOC {}.{}, {}, Count {} Hz",
        name(i.board), i.mc_rev, i.ioc_chip_rev, i.ioc_board_rev, i.cpu, i.count_hz
    );
    if let Some(hz) = i.disagrees {
        let _ = write!(l, " (MC counter says {hz} Hz)");
    }
    let _ = l.write_str("\r\n");
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_banner_names_the_board_revisions_cpu_and_count_rate() {
        let l = format(&Info { board: Board::Indy, mc_rev: 3, ioc_chip_rev: 0, ioc_board_rev: 5, cpu: "R4400PC", count_hz: 75_000_000, disagrees: None });
        assert_eq!(
            core::str::from_utf8(l.bytes()).unwrap(),
            "Windy HAL (IP24 Indy): MC rev 3, IOC 0.5, R4400PC, Count 75000000 Hz\r\n"
        );
    }

    #[test]
    fn each_board_has_its_own_name() {
        assert_eq!(name(Board::Indy), "Windy HAL (IP24 Indy)");
        assert_eq!(name(Board::Indigo2), "Windigo2 HAL (IP22 Indigo2)");
    }

    #[test]
    fn a_disagreeing_second_clock_is_shown() {
        let l = format(&Info { board: Board::Indigo2, mc_rev: 2, ioc_chip_rev: 0, ioc_board_rev: 1, cpu: "R4400SC", count_hz: 100_000_000, disagrees: Some(90_000_000) });
        assert!(core::str::from_utf8(l.bytes()).unwrap().ends_with("Count 100000000 Hz (MC counter says 90000000 Hz)\r\n"));
    }
}
