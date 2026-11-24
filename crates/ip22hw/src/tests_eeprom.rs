//! The CPU-config EEPROM's read sequence against the Indy recorder's EEPROM model.
use crate::rec::Recorder;
use eeprom::{read_word, EPROT, HALF_CLOCK};

fn chip(words: &[(usize, u16)]) -> Recorder {
    let mut r = Recorder::new();
    r.count_step = HALF_CLOCK;
    r.set_eeprom(words);
    r
}

#[test]
fn the_read_command_is_the_opcode_then_the_word_number_most_significant_bit_first() {
    let mut r = chip(&[]);
    read_word(&mut r, 17);
    // 110, then 17 as eight bits
    let bits: std::vec::Vec<u8> = r.eeprom.as_ref().unwrap().cmd.iter().map(|&b| b as u8).collect();
    assert_eq!(bits, [1, 1, 0, 0, 0, 0, 1, 0, 0, 0, 1]);
}

#[test]
fn the_word_is_assembled_from_the_data_in_line_most_significant_bit_first() {
    let mut r = chip(&[(17, 0x0080), (16, 0xffff), (18, 0xffff)]);
    assert_eq!(read_word(&mut r, 17), 0x0080);
    let mut r = chip(&[(17, 0x8001)]);
    assert_eq!(read_word(&mut r, 17), 0x8001);
}

#[test]
fn the_chip_is_deselected_and_protected_afterwards() {
    let mut r = chip(&[]);
    read_word(&mut r, 17);
    let e = r.eeprom.as_ref().unwrap();
    assert!(!e.selected());
    assert_ne!(e.reg & EPROT, 0);
}
