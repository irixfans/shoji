//! Host-to-keyboard commands that the keyboard acknowledges: set the lock LEDs (0xed, mask) and the typematic rate (0xf3, byte).
//! The port driver's poll owns the receive path, so the acknowledge is read there: [`Commands::filter`] takes the reply bytes off the
//! keyboard's stream and [`Commands::step`] says which byte to send next. Reply handling follows IRIX's MACE PS/2 routine (chips
//! devices/mace_ps2): an 0xfe or a missing reply resends, at most twice, and 0xff is ignored.

const SET_LEDS: u8 = 0xed;
const SET_TYPEMATIC: u8 = 0xf3;
const ACK: u8 = 0xfa;
const RESEND: u8 = 0xfe;
const IGNORED: u8 = 0xff;
/// Resends of one byte before the command is given up.
pub const MAX_RESENDS: u8 = 2;
/// Polls without a reply before a resend: IRIX waits 400 polls of 250 us (100 ms), and the driver's poll runs every 15 ms.
pub const TIMEOUT_POLLS: u8 = 7;

/// Repeats per second, in tenths, for rate codes 0 to 31 (the IBM keyboard's table; a software expectation, not read from a keyboard).
const RATES: [u16; 32] = [
    300, 267, 240, 218, 200, 185, 171, 160, 150, 133, 120, 109, 100, 92, 86, 80, 75, 67, 60, 55, 50, 46, 43, 40, 37, 33, 30, 27, 25, 23, 21, 20,
];

/// The typematic byte for `rate` repeats per second and `delay_ms` before the first: bits 6:5 the delay (250, 500, 750 or 1000 ms), bits 4:0 the
/// nearest rate code.
pub fn typematic_byte(rate: u16, delay_ms: u16) -> u8 {
    let delay = ((delay_ms.saturating_add(125) / 250).clamp(1, 4) - 1) as u8;
    let want = rate.saturating_mul(10);
    let mut best = 0;
    for (i, r) in RATES.iter().enumerate() {
        if r.abs_diff(want) < RATES[best].abs_diff(want) {
            best = i;
        }
    }
    delay << 5 | best as u8
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Idle,
    /// The byte at `at` of `seq` is out and waits for its reply, `polls` polls so far, `resends` resends so far.
    Sent { polls: u8, resends: u8 },
    /// The last byte was acknowledged and the next one is to go out at the next step.
    Next,
    /// The byte at `at` is to be sent again at the next step.
    Again { resends: u8 },
}

pub struct Commands {
    seq: [u8; 2],
    at: usize,
    state: State,
    /// Requests that came in while a command was in flight; the newest wins.
    leds: Option<u8>,
    rate: Option<u8>,
}

impl Commands {
    pub const fn new() -> Commands {
        Commands { seq: [0; 2], at: 0, state: State::Idle, leds: None, rate: None }
    }

    /// Asks for the lock LEDs in `mask` (scroll 1, num 2, caps 4: the keyboard's LED byte has the same bits).
    pub fn set_leds(&mut self, mask: u16) {
        self.leds = Some(mask as u8 & 7);
    }

    pub fn set_typematic(&mut self, rate: u16, delay_ms: u16) {
        self.rate = Some(typematic_byte(rate, delay_ms));
    }

    pub fn busy(&self) -> bool {
        self.state != State::Idle || self.leds.is_some() || self.rate.is_some()
    }

    /// Takes a byte received from the keyboard: true when it was the reply to the byte in flight (and so is no scan code).
    pub fn filter(&mut self, b: u8) -> bool {
        let State::Sent { resends, .. } = self.state else { return false };
        match b {
            ACK => {
                self.at += 1;
                self.state = if self.at < self.seq.len() { State::Next } else { State::Idle };
                true
            }
            RESEND => {
                self.resend(resends);
                true
            }
            IGNORED => true,
            _ => false,
        }
    }

    fn resend(&mut self, resends: u8) {
        self.state = if resends >= MAX_RESENDS { State::Idle } else { State::Again { resends: resends + 1 } };
    }

    /// Once per poll, after the received bytes went through [`Commands::filter`]: the byte to send now, if any.
    pub fn step(&mut self) -> Option<u8> {
        match self.state {
            State::Idle => {
                let (cmd, arg) = if let Some(m) = self.leds.take() {
                    (SET_LEDS, m)
                } else if let Some(r) = self.rate.take() {
                    (SET_TYPEMATIC, r)
                } else {
                    return None;
                };
                self.seq = [cmd, arg];
                self.at = 0;
                self.state = State::Sent { polls: 0, resends: 0 };
                Some(cmd)
            }
            State::Next => {
                self.state = State::Sent { polls: 0, resends: 0 };
                Some(self.seq[self.at])
            }
            State::Again { resends } => {
                self.state = State::Sent { polls: 0, resends };
                Some(self.seq[self.at])
            }
            State::Sent { polls, resends } => {
                if polls + 1 >= TIMEOUT_POLLS {
                    self.resend(resends);
                    return self.step();
                }
                self.state = State::Sent { polls: polls + 1, resends };
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the machine against a keyboard that answers `replies` in order (None: no answer), returning the bytes sent.
    fn run(c: &mut Commands, replies: &[Option<u8>]) -> std::vec::Vec<u8> {
        let mut sent = std::vec::Vec::new();
        let mut replies = replies.iter();
        for _ in 0..200 {
            if let Some(b) = c.step() {
                sent.push(b);
                if let Some(Some(r)) = replies.next() {
                    assert!(c.filter(*r));
                }
            } else if !c.busy() {
                break;
            }
        }
        sent
    }

    #[test]
    fn the_led_command_sends_the_command_then_the_mask_each_after_an_acknowledge() {
        let mut c = Commands::new();
        c.set_leds(0x0005);
        assert_eq!(run(&mut c, &[Some(ACK), Some(ACK)]), [0xed, 0x05]);
        assert!(!c.busy());
    }

    #[test]
    fn nothing_goes_out_when_nothing_is_asked() {
        let mut c = Commands::new();
        assert_eq!((c.step(), c.busy()), (None, false));
    }

    #[test]
    fn a_resend_request_sends_the_byte_again_twice_and_then_gives_up() {
        let mut c = Commands::new();
        c.set_leds(2);
        assert_eq!(run(&mut c, &[Some(RESEND); 3]), [0xed, 0xed, 0xed]);
        assert!(!c.busy());
    }

    #[test]
    fn a_missing_reply_resends_after_the_timeout_and_a_late_acknowledge_goes_on() {
        let mut c = Commands::new();
        c.set_typematic(30, 250);
        assert_eq!(c.step(), Some(0xf3));
        for _ in 0..TIMEOUT_POLLS - 1 {
            assert_eq!(c.step(), None);
        }
        // the timeout poll sends the byte again
        assert_eq!(c.step(), Some(0xf3));
        assert!(c.filter(ACK));
        assert_eq!(c.step(), Some(0x00));
        assert!(c.filter(ACK));
        assert!(!c.busy());
    }

    #[test]
    fn a_keyboard_that_never_answers_is_given_up_after_two_resends() {
        let mut c = Commands::new();
        c.set_leds(1);
        let mut sent = 0;
        for _ in 0..200 {
            sent += c.step().is_some() as u32;
        }
        assert_eq!(sent, 3);
        assert!(!c.busy());
    }

    #[test]
    fn ff_is_ignored_and_scan_codes_are_not_taken() {
        let mut c = Commands::new();
        c.set_leds(1);
        assert_eq!(c.step(), Some(0xed));
        assert!(c.filter(0xff));
        assert!(!c.filter(0x1c));
        assert!(!c.filter(0xf0));
        assert!(c.filter(ACK));
        assert_eq!(c.step(), Some(0x01));
    }

    #[test]
    fn nothing_is_taken_while_no_command_is_in_flight() {
        let mut c = Commands::new();
        assert!(!c.filter(ACK));
        assert!(!c.filter(RESEND));
    }

    #[test]
    fn a_request_made_during_a_command_waits_and_the_newest_wins() {
        let mut c = Commands::new();
        c.set_leds(1);
        assert_eq!(c.step(), Some(0xed));
        c.set_leds(2);
        c.set_leds(4);
        assert!(c.filter(ACK));
        assert_eq!(c.step(), Some(0x01));
        assert!(c.filter(ACK));
        assert_eq!(run(&mut c, &[Some(ACK), Some(ACK)]), [0xed, 0x04]);
    }

    #[test]
    fn the_mask_keeps_only_the_three_lock_bits() {
        let mut c = Commands::new();
        c.set_leds(0xffff);
        assert_eq!(run(&mut c, &[Some(ACK), Some(ACK)]), [0xed, 0x07]);
    }

    #[test]
    fn the_typematic_byte_is_the_nearest_rate_code_and_delay_code() {
        assert_eq!(typematic_byte(30, 250), 0x00);
        assert_eq!(typematic_byte(2, 1000), 0x7f);
        assert_eq!(typematic_byte(10, 500), 0x2c);
        assert_eq!(typematic_byte(20, 750), 0x44);
        // 25 repeats per second is between 24.0 (code 2) and 26.7 (code 1), and nearer 24.0
        assert_eq!(typematic_byte(25, 250) & 0x1f, 2);
    }
}
