use crate::report::{held, read_back, set, VALUE};

fn wide(s: &[u8]) -> Vec<u16> {
    s.iter().map(|&c| u16::from(c)).collect()
}

fn text(mut l: crate::report::Line) -> String {
    String::from_utf8(l.finish().to_vec()).unwrap()
}

#[test]
fn a_variable_that_is_there_is_reported_and_left_alone() {
    let (l, absent) = held(Ok(&wide(VALUE)), 0);
    assert!(!absent);
    assert_eq!(text(l), "ENVTEST: NTENVTEST=shoji-1\r\n");
}

#[test]
fn an_absent_variable_is_set_and_the_line_carries_both_statuses() {
    let (l, absent) = held(Err(0xc000_0100u32 as i32), 0);
    assert!(absent);
    assert_eq!(text(l), "ENVTEST: NTENVTEST absent (query c0000100, privilege 00000000)\r\n");
}

#[test]
fn a_refused_privilege_shows_in_the_absent_line() {
    let (l, _) = held(Err(0xc000_0061u32 as i32), 0xc000_0061u32 as i32);
    assert_eq!(text(l), "ENVTEST: NTENVTEST absent (query c0000061, privilege c0000061)\r\n");
}

#[test]
fn the_set_and_read_back_lines_are_the_ones_the_check_matches() {
    assert_eq!(text(set(0)), "ENVTEST: set NTENVTEST=shoji-1 status 00000000\r\n");
    assert_eq!(text(set(0xc000_000du32 as i32)), "ENVTEST: set NTENVTEST=shoji-1 status c000000d\r\n");
    assert_eq!(text(read_back(&wide(VALUE))), "ENVTEST: read back NTENVTEST=shoji-1\r\n");
}

#[test]
fn a_value_with_a_wide_character_shows_a_question_mark_and_a_long_one_is_cut_not_overrun() {
    let (l, _) = held(Ok(&[0x41, 0x20ac]), 0);
    assert_eq!(text(l), "ENVTEST: NTENVTEST=A?\r\n");
    let long = vec![0x41u16; 300];
    let (l, _) = held(Ok(&long), 0);
    assert_eq!(text(l).len(), 120, "the buffer is full, so the line ends there and there is no room for CR LF");
}
