//! The program's lines, and what to do with what the variable held.

pub const NAME: &[u8] = b"NTENVTEST";
pub const VALUE: &[u8] = b"shoji-1";

/// What the variable held: its value (UTF-16, no NUL), or the failing status.
pub type Held<'a> = Result<&'a [u16], i32>;

/// One console line in ASCII.
pub struct Line {
    b: [u8; 120],
    n: usize,
}

impl Line {
    pub fn new() -> Line {
        Line { b: [0; 120], n: 0 }
    }
    pub fn text(&mut self, s: &[u8]) -> &mut Line {
        for &c in s {
            if let Some(slot) = self.b.get_mut(self.n) {
                *slot = c;
                self.n += 1;
            }
        }
        self
    }
    pub fn wide(&mut self, s: &[u16]) -> &mut Line {
        for &c in s {
            self.text(&[if c < 0x80 { c as u8 } else { b'?' }]);
        }
        self
    }
    pub fn hex(&mut self, v: u32) -> &mut Line {
        for i in (0..8).rev() {
            self.text(&[b"0123456789abcdef"[(v >> (4 * i) & 15) as usize]]);
        }
        self
    }
    /// The text so far and a CR LF.
    pub fn finish(&mut self) -> &[u8] {
        self.text(b"\r\n");
        self.b.get(..self.n).unwrap_or(&[])
    }
}

/// The line for what the variable held now, and whether it was absent (so the program sets it). `privilege` is the status of enabling the
/// firmware-variable privilege, shown because an absent answer and a refused privilege look alike.
pub fn held(value: Held, privilege: i32) -> (Line, bool) {
    let mut l = Line::new();
    l.text(b"ENVTEST: ").text(NAME);
    match value {
        Ok(v) => {
            l.text(b"=").wide(v);
            (l, false)
        }
        Err(st) => {
            l.text(b" absent (query ").hex(st as u32).text(b", privilege ").hex(privilege as u32).text(b")");
            (l, true)
        }
    }
}

pub fn set(status: i32) -> Line {
    let mut l = Line::new();
    l.text(b"ENVTEST: set ").text(NAME).text(b"=").text(VALUE).text(b" status ").hex(status as u32);
    l
}

pub fn read_back(value: &[u16]) -> Line {
    let mut l = Line::new();
    l.text(b"ENVTEST: read back ").text(NAME).text(b"=").wide(value);
    l
}
