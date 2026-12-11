//! Scan code set 2 (what the keyboard sends) to set 1 (what NT's keyboard class expects); the
//! 8042 did this in hardware, the MACE PS/2 block does not.
#![no_std]

pub mod cmd;
pub mod mouse;

/// Set 1 make code for each set 2 make code; 0 means no key.
const BASE: [u8; 0x84] = {
    let mut t = [0u8; 0x84];
    let pairs: [(u8, u8); 87] = [
        (0x01, 0x43), (0x03, 0x3f), (0x04, 0x3d), (0x05, 0x3b), (0x06, 0x3c), (0x07, 0x58),
        (0x09, 0x44), (0x0a, 0x42), (0x0b, 0x40), (0x0c, 0x3e), (0x0d, 0x0f), (0x0e, 0x29),
        (0x11, 0x38), (0x12, 0x2a), (0x14, 0x1d), (0x15, 0x10), (0x16, 0x02), (0x1a, 0x2c),
        (0x1b, 0x1f), (0x1c, 0x1e), (0x1d, 0x11), (0x1e, 0x03), (0x21, 0x2e), (0x22, 0x2d),
        (0x23, 0x20), (0x24, 0x12), (0x25, 0x05), (0x26, 0x04), (0x29, 0x39), (0x2a, 0x2f),
        (0x2b, 0x21), (0x2c, 0x14), (0x2d, 0x13), (0x2e, 0x06), (0x31, 0x31), (0x32, 0x30),
        (0x33, 0x23), (0x34, 0x22), (0x35, 0x15), (0x36, 0x07), (0x3a, 0x32), (0x3b, 0x24),
        (0x3c, 0x16), (0x3d, 0x08), (0x3e, 0x09), (0x41, 0x33), (0x42, 0x25), (0x43, 0x17),
        (0x44, 0x18), (0x45, 0x0b), (0x46, 0x0a), (0x49, 0x34), (0x4a, 0x35), (0x4b, 0x26),
        (0x4c, 0x27), (0x4d, 0x19), (0x4e, 0x0c), (0x52, 0x28), (0x54, 0x1a), (0x55, 0x0d),
        (0x58, 0x3a), (0x59, 0x36), (0x5a, 0x1c), (0x5b, 0x1b), (0x5d, 0x2b), (0x61, 0x56),
        (0x66, 0x0e), (0x69, 0x4f), (0x6b, 0x4b), (0x6c, 0x47), (0x70, 0x52), (0x71, 0x53),
        (0x72, 0x50), (0x73, 0x4c), (0x74, 0x4d), (0x75, 0x48), (0x76, 0x01), (0x77, 0x45),
        (0x78, 0x57), (0x79, 0x4e), (0x7a, 0x51), (0x7b, 0x4a), (0x7c, 0x37), (0x7d, 0x49),
        (0x7e, 0x46), (0x83, 0x41), (0x00, 0x00),
    ];
    let mut i = 0;
    while i < pairs.len() {
        t[pairs[i].0 as usize] = pairs[i].1;
        i += 1;
    }
    t
};

/// Set 1 code (without the 0xe0 prefix) for each set 2 code that follows 0xe0.
const EXTENDED: [(u8, u8); 18] = [
    (0x11, 0x38), (0x14, 0x1d), (0x1f, 0x5b), (0x27, 0x5c), (0x2f, 0x5d), (0x4a, 0x35),
    (0x5a, 0x1c), (0x69, 0x4f), (0x6b, 0x4b), (0x6c, 0x47), (0x70, 0x52), (0x71, 0x53),
    (0x72, 0x50), (0x74, 0x4d), (0x75, 0x48), (0x7a, 0x51), (0x7d, 0x49), (0x7c, 0x37),
];

const BREAK: u8 = 0xf0;
const EXT: u8 = 0xe0;
const PAUSE: u8 = 0xe1;

/// Pause sends `e1 14 77 e1 f0 14 f0 77` and no break code; set 1 has `e1 1d 45 e1 9d c5`.
const PAUSE_SET2: [u8; 7] = [0x14, 0x77, 0xe1, 0xf0, 0x14, 0xf0, 0x77];
const PAUSE_SET1: [u8; 6] = [0xe1, 0x1d, 0x45, 0xe1, 0x9d, 0xc5];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Idle,
    Break,
    Ext,
    ExtBreak,
    Pause(u8),
}

/// Up to six bytes out for one byte in.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Out {
    bytes: [u8; 6],
    len: u8,
}

impl Out {
    pub fn as_slice(&self) -> &[u8] {
        self.bytes.get(..self.len as usize).unwrap_or(&[])
    }
    fn one(a: u8) -> Out {
        let mut o = Out::default();
        o.bytes[0] = a;
        o.len = 1;
        o
    }
    fn two(a: u8, b: u8) -> Out {
        let mut o = Out::one(a);
        o.bytes[1] = b;
        o.len = 2;
        o
    }
}

pub struct Translator {
    state: State,
}

impl Default for Translator {
    fn default() -> Self {
        Translator { state: State::Idle }
    }
}

impl Translator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds one byte from the keyboard. Unknown codes and protocol bytes (ack, self-test
    /// pass, resend) produce no output.
    pub fn feed(&mut self, byte: u8) -> Out {
        let none = Out::default();
        match self.state {
            State::Idle => match byte {
                BREAK => self.go(State::Break),
                EXT => self.go(State::Ext),
                PAUSE => self.go(State::Pause(0)),
                _ => self.make(byte, 0x00),
            },
            State::Break => {
                self.state = State::Idle;
                self.make(byte, 0x80)
            }
            State::Ext => match byte {
                BREAK => self.go(State::ExtBreak),
                _ => {
                    self.state = State::Idle;
                    self.extended(byte, 0x00)
                }
            },
            State::ExtBreak => {
                self.state = State::Idle;
                self.extended(byte, 0x80)
            }
            State::Pause(n) => {
                if PAUSE_SET2.get(n as usize) != Some(&byte) {
                    self.state = State::Idle;
                    return none;
                }
                if n as usize + 1 == PAUSE_SET2.len() {
                    self.state = State::Idle;
                    let mut o = Out::default();
                    o.bytes = PAUSE_SET1;
                    o.len = 6;
                    return o;
                }
                self.state = State::Pause(n + 1);
                none
            }
        }
    }

    fn go(&mut self, s: State) -> Out {
        self.state = s;
        Out::default()
    }

    fn make(&self, code: u8, flag: u8) -> Out {
        match BASE.get(code as usize) {
            Some(&c) if c != 0 => Out::one(c | flag),
            _ => Out::default(),
        }
    }

    fn extended(&self, code: u8, flag: u8) -> Out {
        EXTENDED.iter().find(|&&(s2, _)| s2 == code).map_or(Out::default(), |&(_, s1)| Out::two(EXT, s1 | flag))
    }
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    fn run(input: &[u8]) -> Vec<u8> {
        let mut t = Translator::new();
        input.iter().flat_map(|&b| t.feed(b).as_slice().to_vec()).collect()
    }

    #[test]
    fn letters_translate_on_make_and_break() {
        assert_eq!(run(&[0x1c]), [0x1e]); // A
        assert_eq!(run(&[0xf0, 0x1c]), [0x9e]);
        assert_eq!(run(&[0x5a, 0xf0, 0x5a]), [0x1c, 0x9c]); // Enter
        assert_eq!(run(&[0x76]), [0x01]); // Esc
        assert_eq!(run(&[0x29]), [0x39]); // Space
    }

    #[test]
    fn the_number_row_and_function_keys() {
        let nums = [0x16, 0x1e, 0x26, 0x25, 0x2e, 0x36, 0x3d, 0x3e, 0x46, 0x45];
        let want: Vec<u8> = (2..=11).collect();
        assert_eq!(run(&nums), want);
        let fkeys = [0x05, 0x06, 0x04, 0x0c, 0x03, 0x0b, 0x83, 0x0a, 0x01, 0x09, 0x78, 0x07];
        let want: Vec<u8> = std::vec![0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x57, 0x58];
        assert_eq!(run(&fkeys), want);
    }

    #[test]
    fn extended_keys_keep_their_prefix() {
        assert_eq!(run(&[0xe0, 0x14]), [0xe0, 0x1d]); // right Ctrl
        assert_eq!(run(&[0xe0, 0xf0, 0x14]), [0xe0, 0x9d]);
        assert_eq!(run(&[0xe0, 0x75]), [0xe0, 0x48]); // Up
        assert_eq!(run(&[0xe0, 0x72]), [0xe0, 0x50]); // Down
        assert_eq!(run(&[0xe0, 0x6b]), [0xe0, 0x4b]); // Left
        assert_eq!(run(&[0xe0, 0x74]), [0xe0, 0x4d]); // Right
        assert_eq!(run(&[0xe0, 0x71]), [0xe0, 0x53]); // Delete
        assert_eq!(run(&[0xe0, 0x5a]), [0xe0, 0x1c]); // keypad Enter
    }

    #[test]
    fn modifiers_are_not_confused_with_their_extended_twins() {
        assert_eq!(run(&[0x11]), [0x38]); // left Alt
        assert_eq!(run(&[0xe0, 0x11]), [0xe0, 0x38]); // right Alt
        assert_eq!(run(&[0x14]), [0x1d]); // left Ctrl
        assert_eq!(run(&[0x12, 0x59]), [0x2a, 0x36]);
    }

    #[test]
    fn pause_is_a_fixed_sequence_with_no_break() {
        assert_eq!(run(&[0xe1, 0x14, 0x77, 0xe1, 0xf0, 0x14, 0xf0, 0x77]), [0xe1, 0x1d, 0x45, 0xe1, 0x9d, 0xc5]);
    }

    #[test]
    fn protocol_bytes_and_unknown_codes_produce_nothing() {
        assert_eq!(run(&[0xfa, 0xaa, 0xfe]), []);
        assert_eq!(run(&[0x02]), []);
        assert_eq!(run(&[0xe0, 0x02]), []);
        assert_eq!(run(&[0xf0, 0x02]), []);
    }

    #[test]
    fn state_recovers_after_a_bad_pause_sequence() {
        assert_eq!(run(&[0xe1, 0x99, 0x1c]), [0x1e]);
    }

    #[test]
    fn every_set_1_code_is_distinct() {
        let mut seen = [false; 256];
        for &c in BASE.iter() {
            if c != 0 {
                assert!(!seen[c as usize], "duplicate {c:#x}");
                seen[c as usize] = true;
            }
        }
    }
}
