//! The DS2502 ID chip, bit-banged on two bits of the MACE ISA control word with
//! CRIME-timer delays, and the board Ethernet address it holds.

use crate::regs::MACE_ISA_MISC;

/// The control word's bit 2 drives the line (clear pulls it low) and bit 3
/// reads it.
const LINE_DRIVE: u64 = 0x4;
const LINE_SENSE: u64 = 0x8;

const CMD_READ_ROM: u8 = 0x33;
const CMD_READ_MEMORY: u8 = 0xf0;
const FAMILY_DS2502: u8 = 0x09;
const PRESENCE_POLLS: u32 = 150;
/// Bytes in the chip's memory; a read from `addr` returns the rest of them.
const MEMORY_BYTES: i32 = 128;

// 0x81049ef0, 0x81049f1c, 0x81049f48
const MSG_NO_PRESENCE: &[u8] = b"ds2502_init: presence pulse not detected\n\0";
const MSG_ROM_FAILED: &[u8] = b"ds2502_get_eaddr: ds2502_read_rom failed!\n\0";
const MSG_RAM_FAILED: &[u8] = b"ds2502_get_eaddr: ds2502_read_ram failed!\n\0";

/// Calls `ds2502_get_eaddr`.
pub fn ds2502_get_eaddr_thunk(out: *mut u8) {
    ds2502_get_eaddr(out);
}

/// The ASCII digit for 0..15, lower case.
pub fn hex_digit_char(n: i16) -> u8 {
    (if n < 10 { n + 48 } else { n + 87 }) as u8
}

/// Writes the board's address into `buf` as `xx:xx:xx:xx:xx:xx`. The caller's
/// buffer supplies the terminating zero.
pub fn eaddr_to_string(buf: *mut u8) {
    let mut mac = [0u8; 6];
    ds2502_get_eaddr(mac.as_mut_ptr());
    for (i, &b) in mac.iter().enumerate() {
        unsafe {
            *buf.add(3 * i) = hex_digit_char(i16::from(b >> 4));
            *buf.add(3 * i + 1) = hex_digit_char(i16::from(b & 0xf));
            if i < 5 {
                *buf.add(3 * i + 2) = b':';
            }
        }
    }
}

/// One step of the CRC-8 shift register (x^8 + x^5 + x^4 + 1) fed `bit`.
pub fn ds2502_crc8_step(bit: u32, crc: *mut u8) {
    unsafe { *crc = crc8_next(*crc, bit) }
}

fn crc8_next(crc: u8, bit: u32) -> u8 {
    let feedback = (crc ^ bit as u8) & 1 != 0;
    (crc >> 1) ^ if feedback { 0x8c } else { 0 }
}

/// Feeds the bits of `byte`, least significant first.
fn crc_feed(crc: &mut u8, byte: u8) {
    for k in 0..8 {
        ds2502_crc8_step(u32::from(byte >> k) & 1, crc);
    }
}

/// Pulls the line low for `us` microseconds, then lets go.
pub fn onewire_pull_low_slot(us: u32) {
    let w = ext::r64(MACE_ISA_MISC);
    ext::w64(MACE_ISA_MISC, w & !LINE_DRIVE);
    ext::delay_us(us);
    let w = ext::r64(MACE_ISA_MISC);
    ext::w64(MACE_ISA_MISC, w | LINE_DRIVE);
}

/// Reset pulse, then wait up to 150 microseconds for the chip to answer
/// by pulling the line low.
pub fn ds2502_init() -> bool {
    let mut polls = PRESENCE_POLLS;
    onewire_pull_low_slot(500);
    ext::delay_us(15);
    loop {
        if ext::r64(MACE_ISA_MISC) & LINE_SENSE == 0 {
            break;
        }
        ext::delay_us(1);
        polls -= 1;
        if polls == 0 {
            break;
        }
    }
    if polls == 0 {
        ext::print(MSG_NO_PRESENCE.as_ptr());
        return false;
    }
    ext::delay_us(1000);
    true
}

/// Sends `n` bytes, least significant bit first: a one is a short low pulse
/// and a recovery wait, a zero is one long low pulse.
pub fn onewire_write_bytes(buf: *const u8, n: u32) {
    for i in 0..n as usize {
        let mut byte = unsafe { *buf.add(i) };
        for _ in 0..8 {
            if byte & 1 != 0 {
                onewire_pull_low_slot(8);
                ext::delay_us(60);
            } else {
                onewire_pull_low_slot(90);
            }
            byte >>= 1;
        }
    }
}

/// Clears `buf`, then reads `n` bytes least significant bit first: a short
/// low pulse, a 1 microsecond wait and a sample of the line.
pub fn onewire_read_bytes(buf: *mut u8, n: u32) {
    for i in 0..n as usize {
        unsafe { *buf.add(i) = 0 };
    }
    for i in 0..n as usize {
        for k in 0..8 {
            onewire_pull_low_slot(8);
            ext::delay_us(1);
            let high = ext::r64(MACE_ISA_MISC) & LINE_SENSE != 0;
            unsafe { *buf.add(i) |= u8::from(high) << k };
            ext::delay_us(100);
        }
    }
}

/// Read-ROM: command 0x33, the family byte (must be 9), six serial bytes and
/// the CRC over all of them. Always reads six bytes into `out`; `n` is how many
/// of them the CRC covers.
pub fn ds2502_read_rom(out: *mut u8, n: u32) -> bool {
    let mut family = CMD_READ_ROM;
    onewire_write_bytes(&family, 1);
    onewire_read_bytes(&mut family, 1);
    if family != FAMILY_DS2502 {
        return false;
    }
    onewire_read_bytes(out, 6);
    let mut sent_crc = 0u8;
    onewire_read_bytes(&mut sent_crc, 1);
    let mut crc = 0u8;
    crc_feed(&mut crc, family);
    for i in 0..n as usize {
        crc_feed(&mut crc, unsafe { *out.add(i) });
    }
    crc_feed(&mut crc, sent_crc);
    crc == 0
}

/// Read-memory: command 0xf0 and a 16-bit address, the chip's CRC of those
/// three bytes, then the rest of the 128-byte memory and a CRC over it. The
/// first `n` bytes are copied to `out`.
pub fn ds2502_read_ram(out: *mut u8, n: u32, addr: u32) -> bool {
    for i in 0..n as usize {
        unsafe { *out.add(i) = 0 };
    }
    let mut page = [0u8; MEMORY_BYTES as usize];
    page[..3].copy_from_slice(&[CMD_READ_MEMORY, addr as u8, (addr >> 8) as u8]);
    let mut crc = 0u8;
    for &b in &page[..3] {
        crc_feed(&mut crc, b);
    }
    onewire_write_bytes(page.as_ptr(), 3);
    page = [0; MEMORY_BYTES as usize];
    onewire_read_bytes(page.as_mut_ptr(), 1);
    if crc != page[0] {
        return false;
    }
    let count = MEMORY_BYTES - addr as i32;
    onewire_read_bytes(page.as_mut_ptr(), count.max(0) as u32);
    let mut sent_crc = 0u8;
    onewire_read_bytes(&mut sent_crc, 1);
    for i in 0..n as usize {
        unsafe { *out.add(i) = page[i] };
    }
    crc = 0;
    for i in 0..count.max(0) as usize {
        crc_feed(&mut crc, page[i]);
    }
    crc_feed(&mut crc, sent_crc);
    crc == 0
}

/// The six Ethernet address bytes the chip holds, most significant first, or
/// ff:ff:ff:ff:ff:ff after a message when it does not answer.
pub fn ds2502_get_eaddr(out: *mut u8) {
    let mut page = [0u8; 6];
    let ok = if !ds2502_init() {
        false
    } else if !ds2502_read_rom(page.as_mut_ptr(), 6) {
        ext::print(MSG_ROM_FAILED.as_ptr());
        false
    } else if !ds2502_read_ram(page.as_mut_ptr(), 6, 0) {
        ext::print(MSG_RAM_FAILED.as_ptr());
        false
    } else {
        true
    };
    for i in 0..6 {
        unsafe { *out.add(i) = if ok { page[5 - i] } else { 0xff } };
    }
}

#[cfg(not(test))]
mod ext {
    pub use crate::hw::{r64, w64};
    pub use crate::hw_primitives::delay_us_second_copy as delay_us;

    pub fn print(msg: *const u8) {
        unsafe { crate::libc_stdio::printf_console(msg) };
    }
}

#[cfg(test)]
mod ext {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::mem::take;

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Ev {
        Read,
        Write(u64),
        Delay(u32),
    }

    /// The control word and a DS2502 behind it, told apart by slot timing.
    #[derive(Default)]
    pub struct Bus {
        pub log: Vec<Ev>,
        pub printed: Vec<String>,
        pub absent: bool,
        pub family: u8,
        pub serial: [u8; 6],
        pub page: Vec<u8>,
        pub word: u64,
        pub low_us: Option<u32>,
        pub slot_one_us: bool,
        pub presence: bool,
        pub sample: bool,
        pub acc: u8,
        pub nbits: u8,
        pub phase: u8,
        pub addr: Vec<u8>,
        pub out: VecDeque<u8>,
    }

    thread_local!(pub static BUS: RefCell<Bus> = RefCell::new(Bus::default()));

    pub fn crc(bytes: &[u8]) -> u8 {
        let mut c = 0;
        bytes.iter().for_each(|&b| crc_feed(&mut c, b));
        c
    }

    impl Bus {
        fn queue(&mut self, bytes: &[u8]) {
            for &b in bytes {
                (0..8).for_each(|k| self.out.push_back((b >> k) & 1));
            }
        }

        fn bit_in(&mut self, bit: u8) {
            self.acc |= bit << self.nbits;
            self.nbits += 1;
            if self.nbits < 8 {
                return;
            }
            let b = take(&mut self.acc);
            self.nbits = 0;
            match (self.phase, b) {
                (0, CMD_READ_ROM) => {
                    let mut rom = vec![self.family];
                    rom.extend(self.serial);
                    rom.push(crc(&rom));
                    self.queue(&rom);
                }
                (0, CMD_READ_MEMORY) => self.phase = 1,
                (1, _) => {
                    self.addr.push(b);
                    if self.addr.len() == 2 {
                        let a = usize::from(self.addr[0]) | usize::from(self.addr[1]) << 8;
                        let data = self.page[a..].to_vec();
                        let mut reply = vec![crc(&[CMD_READ_MEMORY, self.addr[0], self.addr[1]])];
                        reply.extend(&data);
                        reply.push(crc(&data));
                        self.queue(&reply);
                    }
                }
                _ => {}
            }
        }
    }

    pub fn r64(a: u32) -> u64 {
        assert_eq!(a, MACE_ISA_MISC);
        BUS.with(|b| {
            let mut b = b.borrow_mut();
            b.log.push(Ev::Read);
            let mut v = b.word | LINE_SENSE;
            if b.presence && !b.absent {
                b.presence = false;
                v &= !LINE_SENSE;
            } else if b.sample {
                b.sample = false;
                if b.out.pop_front() == Some(0) {
                    v &= !LINE_SENSE;
                }
            }
            v
        })
    }

    pub fn w64(a: u32, v: u64) {
        assert_eq!(a, MACE_ISA_MISC);
        BUS.with(|b| {
            let mut b = b.borrow_mut();
            b.log.push(Ev::Write(v));
            b.word = v;
            if v & LINE_DRIVE == 0 {
                b.low_us = Some(0);
            } else if let Some(us) = b.low_us.take() {
                match us {
                    400.. => {
                        let keep = Bus { log: take(&mut b.log), printed: take(&mut b.printed), page: take(&mut b.page),
                            absent: b.absent, family: b.family, serial: b.serial, presence: true, word: v, ..Bus::default() };
                        *b = keep;
                    }
                    8 => b.slot_one_us = true,
                    90 => b.bit_in(0),
                    _ => panic!("slot of {us} us"),
                }
            }
        })
    }

    pub fn delay_us(us: u32) {
        BUS.with(|b| {
            let mut b = b.borrow_mut();
            b.log.push(Ev::Delay(us));
            if let Some(l) = b.low_us.as_mut() {
                *l += us;
            } else if take(&mut b.slot_one_us) {
                match us {
                    60 => b.bit_in(1),
                    1 => b.sample = true,
                    _ => panic!("recovery of {us} us"),
                }
            }
        })
    }

    pub fn print(msg: *const u8) {
        let s = unsafe { core::ffi::CStr::from_ptr(msg.cast()) }.to_str().unwrap().to_string();
        BUS.with(|b| b.borrow_mut().printed.push(s));
    }
}

#[cfg(test)]
mod tests {
    use super::ext::*;
    use super::*;

    fn bus(serial: [u8; 6], page_head: [u8; 6]) {
        let mut page = vec![0x5a; 128];
        page[..6].copy_from_slice(&page_head);
        BUS.with(|b| *b.borrow_mut() = Bus { serial, page, family: FAMILY_DS2502, ..Bus::default() });
    }

    #[test]
    fn crc_matches_the_dallas_example() {
        assert_eq!(crc(&[0x02, 0x1c, 0xb8, 0x01, 0x00, 0x00, 0x00]), 0xa2);
        let mut c = 0xa2u8;
        ds2502_crc8_step(1, &mut c);
        assert_eq!(c, crc8_next(0xa2, 1));
    }

    #[test]
    fn a_slot_is_four_accesses_around_the_delay() {
        BUS.with(|b| *b.borrow_mut() = Bus::default());
        onewire_pull_low_slot(90);
        BUS.with(|b| {
            let log = &b.borrow().log;
            assert_eq!(log[..], [Ev::Read, Ev::Write(8), Ev::Delay(90), Ev::Read, Ev::Write(0xc)]);
        });
    }

    #[test]
    fn a_one_bit_is_a_short_pulse_and_a_wait_and_a_zero_a_long_pulse() {
        BUS.with(|b| *b.borrow_mut() = Bus::default());
        onewire_write_bytes([0b0000_0101u8].as_ptr(), 1);
        let delays: Vec<u32> = BUS.with(|b| {
            b.borrow().log.iter().filter_map(|e| if let Ev::Delay(d) = e { Some(*d) } else { None }).collect()
        });
        assert_eq!(delays, [8, 60, 90, 8, 60, 90, 90, 90, 90, 90]);
    }

    #[test]
    fn the_address_comes_back_in_order_with_the_chip_bytes_reversed() {
        bus([1, 2, 3, 4, 5, 6], [0x56, 0x34, 0x12, 0x69, 0x00, 0x08]);
        let mut mac = [0u8; 6];
        ds2502_get_eaddr(mac.as_mut_ptr());
        assert_eq!(mac, [0x08, 0x00, 0x69, 0x12, 0x34, 0x56]);
        let mut text = [0u8; 18];
        bus([1, 2, 3, 4, 5, 6], [0x56, 0x34, 0x12, 0x69, 0x00, 0x0a]);
        eaddr_to_string(text.as_mut_ptr());
        assert_eq!(&text[..17], b"0a:00:69:12:34:56");
        BUS.with(|b| assert!(b.borrow().printed.is_empty()));
    }

    #[test]
    fn a_silent_chip_gives_all_ones_after_the_polls_run_out() {
        bus([0; 6], [0; 6]);
        BUS.with(|b| b.borrow_mut().absent = true);
        let mut mac = [0u8; 6];
        ds2502_get_eaddr(mac.as_mut_ptr());
        assert_eq!(mac, [0xff; 6]);
        BUS.with(|b| {
            let b = b.borrow();
            assert_eq!(b.printed, ["ds2502_init: presence pulse not detected\n"]);
            assert_eq!(b.log.iter().filter(|e| **e == Ev::Delay(1)).count(), 150);
        });
    }

    #[test]
    fn a_wrong_family_code_is_reported_as_a_rom_failure() {
        bus([1, 2, 3, 4, 5, 6], [0; 6]);
        BUS.with(|b| b.borrow_mut().family = 0x0b);
        let mut mac = [0u8; 6];
        ds2502_get_eaddr(mac.as_mut_ptr());
        assert_eq!(mac, [0xff; 6]);
        BUS.with(|b| assert_eq!(b.borrow().printed, ["ds2502_get_eaddr: ds2502_read_rom failed!\n"]));
    }
}
