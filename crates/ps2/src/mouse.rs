//! A PS/2 mouse's packets, with the wheel of Microsoft's IntelliMouse protocol: the host sets the sample rate to 200, 100 and 80 in turn,
//! and a mouse that has a wheel then answers Get Device ID with 3 and adds a fourth byte to every packet (the protocol as Linux
//! `psmouse` implements it; a software expectation here, not read from a mouse of ours).

const SET_SAMPLE_RATE: u8 = 0xf3;
const GET_ID: u8 = 0xf2;
const ACK: u8 = 0xfa;
const WHEEL_ID: u8 = 3;
/// The command bytes that ask for the wheel, each acknowledged; the last is Get Device ID, whose reply is the acknowledge and the ID.
pub const WHEEL_SEQUENCE: [u8; 7] = [SET_SAMPLE_RATE, 200, SET_SAMPLE_RATE, 100, SET_SAMPLE_RATE, 80, GET_ID];

/// True when `reply` is just the acknowledge a mouse gives a command byte.
pub fn acked(reply: &[u8]) -> bool {
    reply.first() == Some(&ACK)
}

/// True when the reply to the sequence's last byte is the acknowledge and the wheel mouse's ID.
pub fn is_wheel_id(reply: &[u8]) -> bool {
    reply == [ACK, WHEEL_ID]
}

/// One decoded packet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Packet {
    /// Bit 0 left, bit 1 right, bit 2 middle.
    pub buttons: u8,
    pub dx: i32,
    /// Positive is down, as NT's mouse class driver has it (the mouse sends up as positive).
    pub dy: i32,
    /// Wheel notches, positive away from the user (the mouse sends that as negative).
    pub wheel: i32,
}

pub struct Parser {
    bytes: [u8; 4],
    n: usize,
    wheel: bool,
}

impl Default for Parser {
    fn default() -> Self {
        Self::new()
    }
}

impl Parser {
    pub const fn new() -> Parser {
        Parser { bytes: [0; 4], n: 0, wheel: false }
    }

    /// Switches between three-byte packets and the wheel's four-byte ones, dropping a half-read packet.
    pub fn set_wheel(&mut self, on: bool) {
        self.wheel = on;
        self.n = 0;
    }

    pub fn wheel(&self) -> bool {
        self.wheel
    }

    /// Feeds one byte; a packet comes out when its last byte arrives. A first byte without bit 3 (always set) is skipped, which
    /// puts the stream back in step after a lost byte.
    pub fn feed(&mut self, b: u8) -> Option<Packet> {
        if self.n == 0 && b & 0x08 == 0 {
            return None;
        }
        self.bytes[self.n] = b;
        self.n += 1;
        if self.n < if self.wheel { 4 } else { 3 } {
            return None;
        }
        self.n = 0;
        let h = self.bytes[0];
        let dx = self.bytes[1] as i32 - if h & 0x10 != 0 { 256 } else { 0 };
        let dy = self.bytes[2] as i32 - if h & 0x20 != 0 { 256 } else { 0 };
        // the wheel byte is a signed four-bit count in its low bits
        let wheel = if self.wheel { -(((self.bytes[3] & 0x0f) as i32) << 28 >> 28) } else { 0 };
        Some(Packet { buttons: h & 7, dx, dy: -dy, wheel })
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    fn feed_all(p: &mut Parser, bytes: &[u8]) -> std::vec::Vec<Packet> {
        bytes.iter().filter_map(|&b| p.feed(b)).collect()
    }

    #[test]
    fn a_three_byte_packet_gives_buttons_and_movement_with_y_down() {
        let mut p = Parser::new();
        let got = feed_all(&mut p, &[0x09, 5, 3]);
        assert_eq!(got, [Packet { buttons: 1, dx: 5, dy: -3, wheel: 0 }]);
    }

    #[test]
    fn the_sign_bits_extend_the_movement() {
        let mut p = Parser::new();
        // left and middle down, x -2, y +1 (up)
        let got = feed_all(&mut p, &[0x08 | 0x10 | 0x05, 0xfe, 0x01]);
        assert_eq!(got, [Packet { buttons: 5, dx: -2, dy: -1, wheel: 0 }]);
        let got = feed_all(&mut p, &[0x08 | 0x20, 0, 0xff]);
        assert_eq!(got, [Packet { buttons: 0, dx: 0, dy: 1, wheel: 0 }]);
    }

    #[test]
    fn a_first_byte_without_the_sync_bit_is_skipped() {
        let mut p = Parser::new();
        let got = feed_all(&mut p, &[0x00, 0x77, 0x0a, 1, 1]);
        assert_eq!(got, [Packet { buttons: 2, dx: 1, dy: -1, wheel: 0 }]);
    }

    #[test]
    fn without_the_wheel_packets_are_three_bytes_apart() {
        let mut p = Parser::new();
        assert_eq!(feed_all(&mut p, &[0x08, 0, 0, 0x09, 1, 1]).len(), 2);
    }

    #[test]
    fn the_wheel_mouse_sends_four_bytes_and_the_count_is_signed() {
        let mut p = Parser::new();
        p.set_wheel(true);
        assert!(p.wheel());
        assert_eq!(feed_all(&mut p, &[0x08, 0, 0]), [], "three bytes are not a packet yet");
        // the fourth byte of that packet: one notch toward the user is +1, which scrolls down, so the wheel count is -1
        assert_eq!(p.feed(0x01).map(|k| k.wheel), Some(-1));
        // one notch away from the user is 0x0f (-1), and the full range is -8 to 7
        assert_eq!(feed_all(&mut p, &[0x08, 0, 0, 0x0f]).first().map(|k| k.wheel), Some(1));
        assert_eq!(feed_all(&mut p, &[0x08, 0, 0, 0x08]).first().map(|k| k.wheel), Some(8));
        assert_eq!(feed_all(&mut p, &[0x08, 0, 0, 0x07]).first().map(|k| k.wheel), Some(-7));
    }

    #[test]
    fn the_wheel_byte_keeps_the_buttons_and_movement_of_its_packet() {
        let mut p = Parser::new();
        p.set_wheel(true);
        assert_eq!(feed_all(&mut p, &[0x0a, 4, 2, 0x0e]), [Packet { buttons: 2, dx: 4, dy: -2, wheel: 2 }]);
    }

    #[test]
    fn a_wheel_byte_with_high_bits_set_is_read_through_its_low_four() {
        let mut p = Parser::new();
        p.set_wheel(true);
        // bits 5:4 are buttons 4 and 5 on an ID 4 mouse; the ID 3 reading ignores them
        assert_eq!(feed_all(&mut p, &[0x08, 0, 0, 0x31]).first().map(|k| k.wheel), Some(-1));
    }

    #[test]
    fn switching_modes_drops_a_half_read_packet() {
        let mut p = Parser::new();
        assert_eq!(p.feed(0x08), None);
        assert_eq!(p.feed(1), None);
        p.set_wheel(true);
        assert_eq!(feed_all(&mut p, &[0x09, 1, 1, 0]).len(), 1);
    }

    #[test]
    fn the_sequence_is_the_three_sample_rates_then_get_id() {
        assert_eq!(WHEEL_SEQUENCE, [0xf3, 200, 0xf3, 100, 0xf3, 80, 0xf2]);
    }

    #[test]
    fn only_an_acknowledge_then_id_three_is_a_wheel_mouse() {
        assert!(acked(&[0xfa]));
        assert!(!acked(&[0xfe]));
        assert!(!acked(&[]));
        assert!(is_wheel_id(&[0xfa, 3]));
        assert!(!is_wheel_id(&[0xfa, 0]), "a plain mouse answers ID 0");
        assert!(!is_wheel_id(&[0xfa, 4]), "the five-button mouse is a different protocol");
        assert!(!is_wheel_id(&[3]));
        assert!(!is_wheel_id(&[]));
    }
}
