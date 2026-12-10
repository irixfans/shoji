use alloc::vec;
use alloc::vec::Vec;
use kona::glsub::{Submit, FLAG_FINISH, MAX_WORDS};
use kona::glwire::{self, Bad};

use crate::submit::bodies;

#[test]
fn a_small_run_is_one_body_the_server_parses() {
    let run = [0x5b, 0, 0x90, 1, 2, 3, 0x71, 0];
    let b = bodies(7, &run, false).unwrap();
    assert_eq!(b.len(), 1);
    let s = Submit::parse(&b[0]).unwrap();
    assert_eq!((s.ctx, s.flags, s.len()), (7, 0, 8));
    let mut w = [0u32; 8];
    s.copy_to(&mut w);
    assert_eq!(w, run);
}

#[test]
fn nothing_is_sent_for_no_words() {
    assert_eq!(bodies(1, &[], true).unwrap(), Vec::<Vec<u8>>::new());
}

#[test]
fn a_long_run_is_cut_at_command_boundaries_and_only_the_last_body_finishes() {
    // vertices of 4 words: 2045 is not a multiple of 4, so the cut leaves the last word of the body unused
    let run: Vec<u32> = (0..2 * MAX_WORDS / 4).flat_map(|i| [0x90, i as u32, 0, 0]).collect();
    let b = bodies(3, &run, true).unwrap();
    assert!(b.len() >= 2);
    let mut seen = Vec::new();
    for (i, body) in b.iter().enumerate() {
        let s = Submit::parse(body).unwrap();
        assert!(s.len() <= MAX_WORDS);
        assert_eq!(s.flags == FLAG_FINISH, i == b.len() - 1);
        let mut w = vec![0u32; s.len()];
        s.copy_to(&mut w);
        assert!(glwire::check(&w).is_ok(), "body {i} is whole commands");
        seen.extend(w);
    }
    assert_eq!(seen, run, "the bodies carry every word in order");
}

#[test]
fn a_run_with_a_privileged_or_cut_command_sends_nothing() {
    assert_eq!(bodies(1, &[0x1fc, 1], false), Err(Bad::Unknown(0)));
    assert_eq!(bodies(1, &[0xd2, 0, 0x90, 1], false), Err(Bad::Cut(2)));
}
