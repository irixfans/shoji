//! Cuts a context's words into `TOKENS` escape bodies at command boundaries, each within the display driver's word limit, so the board
//! never sees half a command from one call.
use alloc::vec::Vec;

use gdi_core::glesc::wire::MAX_TOKEN_WORDS;
use mgras::token::{check, frame_len};

/// The runs of whole commands for `words`, each at most `MAX_TOKEN_WORDS` long. None when the stream ends inside a command or one command
/// is longer than a run: nothing is then sent.
pub fn runs(mut words: &[u32]) -> Option<Vec<&[u32]>> {
    check(words).ok()?;
    let mut out = Vec::new();
    while !words.is_empty() {
        let mut n = 0;
        while n < words.len() {
            let c = frame_len(words[n]);
            if n + c > MAX_TOKEN_WORDS {
                break;
            }
            n += c;
        }
        if n == 0 {
            return None;
        }
        let (run, rest) = words.split_at(n);
        out.push(run);
        words = rest;
    }
    Some(out)
}

/// A run as the escape's body: little-endian words.
pub fn body(run: &[u32]) -> Vec<u8> {
    run.iter().flat_map(|w| w.to_le_bytes()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mgras::token::{self, Emit};

    struct W(Vec<u32>);
    impl Emit for W {
        fn word(&mut self, w: u32) {
            self.0.push(w);
        }
    }

    #[test]
    fn a_short_stream_is_one_run_and_its_body_is_little_endian_words() {
        let mut w = W(Vec::new());
        token::flush(&mut w);
        token::swap(&mut w);
        let r = runs(&w.0).unwrap();
        assert_eq!(r.len(), 1);
        // flush 0x3600 and swap 0x3700, each as four little-endian bytes
        assert_eq!(body(r[0]), [0x00, 0x36, 0, 0, 0x00, 0x37, 0, 0]);
    }

    #[test]
    fn a_long_stream_splits_between_commands_never_inside_one() {
        let mut w = W(Vec::new());
        // 5-word viewport commands: 300 of them are 1500 words
        for _ in 0..300 {
            token::viewport(&mut w, [0, 0, 640, 480]);
        }
        let r = runs(&w.0).unwrap();
        assert!(r.len() >= 2);
        assert!(r.iter().all(|run| run.len() <= MAX_TOKEN_WORDS && run.len() % 5 == 0));
        assert_eq!(r.iter().map(|run| run.len()).sum::<usize>(), 1500);
    }

    #[test]
    fn a_cut_command_or_one_longer_than_a_run_sends_nothing() {
        assert!(runs(&[0x3310, 1, 2]).is_none());
        // an inline block of 1100 words
        let mut long = alloc::vec![0x8000_0000u32 | 4400];
        long.extend(core::iter::repeat(0).take(1100));
        assert!(runs(&long).is_none());
    }
}
