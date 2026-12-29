//! Bank classification, bank-control values and the load-map copy; the
//! whole-segment scenarios under Unicorn cover the rest.

use post1::logic::{Bank, Bus, PROBES, bank_control, classify, load_map, probe_pattern, refused, unpack};

const STACK_LO: u32 = 0;
const STACK_HI: u32 = 0x1000;

#[test]
fn probe_pattern_holds_the_complement_above_the_address() {
    assert_eq!(probe_pattern(0x0200_0000), 0xfdff_ffff_0200_0000);
    assert_eq!(probe_pattern(0), 0xffff_ffff_0000_0000);
}

#[test]
fn bank_classification_follows_wrapping() {
    let own = |i: usize| probe_pattern(PROBES[i]);
    assert_eq!(classify(own), Bank::Mb128);
    // A 32 MB part: the writes at +0x02000000 and +0x07fffff8 wrapped onto +0 and +0x01fffff8.
    let wrapped = |i: usize| probe_pattern(PROBES[2 + i % 2]);
    assert_eq!(classify(wrapped), Bank::Mb32);
    assert_eq!(classify(|_| 0), Bank::Empty);
    assert_eq!(classify(|i| if i == 3 { 1 } else { own(i) }), Bank::Empty);
}

#[test]
fn classification_stops_reading_at_the_first_mismatch() {
    let mut reads = Vec::new();
    classify(|i| {
        reads.push(i);
        0
    });
    // The 32 MB check stops at its first read, the 128 MB check at its first.
    assert_eq!(reads, [0, 0]);
}

#[test]
fn bank_control_carries_bit_8_for_large_parts() {
    assert_eq!(bank_control(0, true), 0x100);
    assert_eq!(bank_control(0x0800_0000, true), 0x104);
    assert_eq!(bank_control(0x0200_0000, false), 0x1);
    assert_eq!(bank_control(0x1000_0000, false), 0x8);
}

#[test]
fn chunks_are_refused_when_unaligned() {
    assert!(refused(0x0100_0002, 16, 3, STACK_LO, STACK_HI));
    assert!(refused(0x0100_0000, 18, 3, STACK_LO, STACK_HI));
    assert!(!refused(0x0100_0000, 16, 3, STACK_LO, STACK_HI));
}

#[test]
fn the_overlap_test_reads_the_previous_chunks_end() {
    // The first chunk's "previous end" is the type byte, 3: below the stack
    // page's start only if the page starts above 3, which it does not here.
    assert!(!refused(0x0000_0800, 16, 3, STACK_LO, STACK_HI));
    // A previous end below the page and a chunk above it is refused.
    assert!(refused(0x0010_0000, 16, 0x0010, 0x1000, 0x2000));
    // A previous end inside or above the page is not.
    assert!(!refused(0x0010_0000, 16, 0x1800, 0x1000, 0x2000));
}

struct Ram {
    bytes: Vec<u8>,
    writes: Vec<(u32, u32)>,
}

impl Bus for Ram {
    fn r8(&mut self, a: u32) -> u8 {
        self.bytes[a as usize]
    }
    fn r32(&mut self, a: u32) -> u32 {
        u32::from_be_bytes(self.bytes[a as usize..a as usize + 4].try_into().unwrap())
    }
    fn w8(&mut self, a: u32, v: u8) {
        self.bytes[a as usize] = v;
    }
    fn w32(&mut self, a: u32, v: u32) {
        self.writes.push((a, v));
    }
}

/// A firmware-shaped segment at 0: the first chunk covers the header and its
/// own record, later chunks follow their records, then {entry, 0} and a balance word.
fn segment(chunks: &[(u32, usize)], entry: u32) -> Vec<u8> {
    let mut words = vec![0u32; 16];
    let header_type = 3u32 << 8;
    words[4] = header_type; // byte 0x12 is the third byte of word 4
    let mut data: Vec<u32> = Vec::new();
    for (k, &(addr, len)) in chunks.iter().enumerate() {
        if k == 0 {
            words.push(addr);
            words.push(len as u32);
            while (words.len() * 4) % 16 != 0 {
                words.push(0);
            }
            words.extend((0..(len / 4).saturating_sub(words.len())).map(|i| 0x1111_0000 + i as u32));
            assert_eq!(words.len() * 4, len, "first chunk covers the header");
        } else {
            data.extend([addr, len as u32]);
            data.extend((0..len / 4).map(|i| 0x2200_0000 + i as u32 + k as u32));
        }
    }
    words.extend(data);
    words.extend([entry, 0, 0]);
    let sum = words.iter().fold(0u32, |s, w| s.wrapping_add(*w));
    let last = words.len() - 1;
    words[last] = sum.wrapping_neg();
    words.into_iter().flat_map(u32::to_be_bytes).collect()
}

fn run(bytes: Vec<u8>) -> (Option<u32>, Ram, bool) {
    let mut ram = Ram { bytes, writes: Vec::new() };
    let mut started = false;
    let got = load_map(&mut ram, 0, STACK_LO, STACK_HI, || started = true);
    (got, ram, started)
}

#[test]
fn a_good_load_map_copies_its_chunks_and_returns_the_entry() {
    let img = segment(&[(0x0100_0000, 0x80), (0x0100_1000, 0x40)], 0x8100_0000);
    let (got, ram, started) = run(img);
    assert!(started);
    assert_eq!(got, Some(0x8100_0000));
    // 0x80 + 0x40 bytes in four-word groups of four stores.
    assert_eq!(ram.writes.len(), (0x80 + 0x40) / 4);
    assert_eq!(ram.writes[0].0, 0xa100_0000);
    assert_eq!(ram.writes[0x80 / 4].0, 0xa100_1000);
}

#[test]
fn a_wrong_type_byte_fails_before_any_copy() {
    let mut img = segment(&[(0x0100_0000, 0x80)], 0x8100_0000);
    img[0x12] = 2;
    let (got, ram, started) = run(img);
    assert!(!started);
    assert_eq!(got, None);
    assert!(ram.writes.is_empty());
}

#[test]
fn a_bad_word_sum_fails_after_the_copy() {
    let mut img = segment(&[(0x0100_0000, 0x80)], 0x8100_0000);
    let n = img.len();
    img[n - 1] ^= 1;
    let (got, ram, _) = run(img);
    assert_eq!(got, None);
    assert_eq!(ram.writes.len(), 0x80 / 4);
}

#[test]
fn an_unaligned_chunk_is_refused_before_it_is_copied() {
    let img = segment(&[(0x0100_0002, 0x80)], 0x8100_0000);
    let (got, ram, _) = run(img);
    assert_eq!(got, None);
    assert!(ram.writes.is_empty());
}

/// A packed segment at 0 holding `block`, unpacked to 0x400; `None` when it is refused.
fn unpacked(len: u32, block: &[u8]) -> Option<Vec<u8>> {
    let mut bytes = vec![0; 0x40];
    bytes.extend(len.to_be_bytes());
    bytes.extend((block.len() as u32).to_be_bytes());
    bytes.extend(block);
    bytes.resize(0x800, 0);
    let mut ram = Ram { bytes, writes: Vec::new() };
    unpack(&mut ram, 0, 0x400).then(|| ram.bytes[0x400..0x400 + len as usize].to_vec())
}

#[test]
fn an_lz4_block_unpacks_literals_and_overlapping_matches() {
    // "ab", then 4 + 15 + 3 bytes from 2 back, then the last literals "xyz"
    let block = [0x2f, b'a', b'b', 2, 0, 3, 0x30, b'x', b'y', b'z'];
    let want = [&b"ab"[..], &b"ab".repeat(11), b"xyz"].concat();
    assert_eq!(unpacked(27, &block), Some(want));
}

#[test]
fn a_packed_segment_that_does_not_match_its_lengths_is_refused() {
    assert_eq!(unpacked(3, &[0x20, b'a', b'b']), None);
    assert_eq!(unpacked(1, &[0x20, b'a', b'b']), None);
    // a match reaching back past the start
    assert_eq!(unpacked(8, &[0x10, b'a', 2, 0]), None);
}
