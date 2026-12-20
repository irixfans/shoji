//! The unpacker's deflate against GNU gzip -6: the same bytes for every input, however the input arrives.
#[allow(dead_code)]
#[path = "../src/deflate.rs"]
mod deflate;

use std::alloc::{Layout, alloc_zeroed, dealloc};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Deflate data and trailer for `data`, fed `step` bytes at a time through a ring of `ring` bytes.
fn ours(data: &[u8], step: usize, ring: usize) -> Vec<u8> {
    unsafe {
        let layout = Layout::from_size_align(deflate::Z_BYTES, 16).unwrap();
        let mem = alloc_zeroed(layout) as *mut deflate::Z;
        let mut out = vec![0u8; data.len() + data.len() / 8 + 1024];
        let mut ring_buf = vec![0u8; ring];
        let z = deflate::Z::start(mem, ring_buf.as_ptr(), ring - 1, data.len(), out.as_mut_ptr(), out.len());
        let mut avail = 0;
        loop {
            let need = z.run(avail);
            if need == usize::MAX {
                break;
            }
            assert!(need > avail, "the machine asked for {need} with {avail} there");
            let to = (avail + step).max(need).min(data.len());
            for i in avail..to {
                ring_buf[i & (ring - 1)] = data[i];
            }
            avail = to;
        }
        assert!(z.done());
        let n = z.out_len();
        dealloc(mem as *mut u8, layout);
        out.truncate(n);
        out
    }
}

/// `gzip -6 -n FILE` without its ten-byte header; a file, not a pipe, so that the reads are as long as asked.
fn gzip(data: &[u8], level: &str) -> Vec<u8> {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    static CALLS: AtomicUsize = AtomicUsize::new(0);      // tests run in threads, and two inputs can have the same length
    let f = dir.join(format!("in{}-{}", std::process::id(), CALLS.fetch_add(1, Ordering::Relaxed)));
    std::fs::File::create(&f).unwrap().write_all(data).unwrap();
    let r = Command::new("gzip").args([level, "-n", "-c"]).arg(&f).stdout(Stdio::piped()).output().unwrap();
    std::fs::remove_file(&f).unwrap();
    assert!(r.status.success());
    r.stdout[10..].to_vec()
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
}

fn noise(n: usize, seed: u64) -> Vec<u8> {
    let mut r = Rng(seed);
    (0..n).map(|_| r.next() as u8).collect()
}

/// Words from a small vocabulary: many short and a few long matches, like text.
fn words(n: usize, seed: u64) -> Vec<u8> {
    let mut r = Rng(seed);
    let vocab: Vec<Vec<u8>> = (0..300).map(|_| (0..2 + r.next() % 9).map(|_| b'a' + (r.next() % 26) as u8).collect()).collect();
    let mut v = Vec::new();
    while v.len() < n {
        v.extend_from_slice(&vocab[(r.next() % 300) as usize]);
        v.push(if r.next() % 9 == 0 { b'\n' } else { b' ' });
    }
    v.truncate(n);
    v
}

/// Instruction-like words: a few opcodes with small operands, long repeats of earlier runs, and stretches of noise and zeros.
fn code(n: usize, seed: u64) -> Vec<u8> {
    let mut r = Rng(seed);
    let mut v: Vec<u8> = Vec::new();
    while v.len() < n {
        match r.next() % 12 {
            0 => v.extend(noise(r.next() as usize % 3000, r.next() as u64)),
            1 => v.extend(std::iter::repeat(0).take(r.next() as usize % 700)),
            2 | 3 if v.len() > 40000 => {
                let len = 8 + r.next() as usize % 600;
                let at = v.len() - 1 - (r.next() as usize % 30000).min(v.len() - len - 1);
                for k in 0..len {
                    v.push(v[at + k]);
                }
            }
            _ => {
                for _ in 0..1 + r.next() % 40 {
                    v.extend_from_slice(&(0x27bd0000u32 | (r.next() % 8) << 3 | (r.next() % 3) << 16).to_be_bytes());
                }
            }
        }
    }
    v.truncate(n);
    v
}

fn same(name: &str, data: &[u8]) {
    let want = gzip(data, "-6");
    for (step, ring) in [(usize::MAX / 4, 1 << 22), (100_003, 1 << 22), (4096, 1 << 17), (37, 1 << 17), (65_536, 1 << 17)] {
        if step < 100 && data.len() > 300_000 {
            continue;
        }
        let got = ours(data, step, ring.max(1 << 17));
        if got != want {
            let at = got.iter().zip(&want).position(|(a, b)| a != b);
            panic!("{name} ({} bytes, step {step}): {} bytes against gzip's {}, first difference at {at:?}", data.len(), got.len(), want.len());
        }
    }
}

#[test]
fn nothing_one_byte_and_a_few() {
    for n in [0, 1, 2, 3, 4, 5, 10, 100, 257, 258, 259, 261, 262, 263, 1000] {
        same("noise", &noise(n, 3));
        same("zeros", &vec![0u8; n]);
    }
}

#[test]
fn text_and_noise_of_every_size_around_the_window() {
    for n in [32_767, 32_768, 32_769, 65_279, 65_280, 65_281, 65_535, 65_536, 65_537, 98_304, 131_072, 200_000] {
        same("words", &words(n, n as u64));
        same("noise", &noise(n, n as u64));
    }
}

#[test]
fn zeros_make_the_longest_matches() {
    same("zeros", &vec![0u8; 400_000]);
}

#[test]
fn code_like_data_in_many_blocks() {
    for seed in 1..6 {
        same("code", &code(450_000, seed));
    }
}

#[test]
fn a_block_that_outgrows_the_window_cannot_be_stored() {
    // compressible for long stretches, with incompressible runs that would make a stored block the shortest if it could be
    let mut v = Vec::new();
    for i in 0..12 {
        v.extend(words(30_000, i));
        v.extend(noise(9_000, i + 100));
    }
    same("mixed", &v);
}

#[test]
fn noise_comes_out_stored() {
    let v = noise(500_000, 77);
    let got = ours(&v, usize::MAX / 4, 1 << 22);
    assert_eq!(got, gzip(&v, "-6"));
    assert!(got.len() > v.len());
}

#[test]
fn the_machine_reports_what_it_waits_for_and_no_more() {
    let data = words(200_000, 5);
    unsafe {
        let layout = Layout::from_size_align(deflate::Z_BYTES, 16).unwrap();
        let mem = alloc_zeroed(layout) as *mut deflate::Z;
        let mut out = vec![0u8; 300_000];
        let ring = data.clone();
        let z = deflate::Z::start(mem, ring.as_ptr(), usize::MAX, data.len(), out.as_mut_ptr(), out.len());
        // the first read takes a whole window, so nothing happens before 65,536 bytes are there
        assert_eq!(z.run(0), 65_536);
        assert_eq!(z.run(65_535), 65_536);
        let n = z.run(65_536);
        assert!(n > 65_536 && n < 200_000, "{n}");
        dealloc(mem as *mut u8, layout);
    }
}

#[test]
fn a_stream_that_does_not_fit_is_counted_not_written() {
    let data = noise(10_000, 8);
    unsafe {
        let layout = Layout::from_size_align(deflate::Z_BYTES, 16).unwrap();
        let mem = alloc_zeroed(layout) as *mut deflate::Z;
        let mut out = vec![0xEEu8; 8_000];
        let z = deflate::Z::start(mem, data.as_ptr(), usize::MAX, data.len(), out.as_mut_ptr(), 5_000);
        assert_eq!(z.run(data.len()), usize::MAX);
        assert!(z.out_len() > 10_000);
        assert!(out[5_000..].iter().all(|&b| b == 0xEE));
        dealloc(mem as *mut u8, layout);
    }
}

/// The base I/O monitor (IO6PROM_ELF) against SGI's own stream, when the test bench's file is there.
#[test]
fn sgis_monitor_stream_is_reproduced() {
    let Some(path) = std::env::var("IO6PROM_ELF").ok().filter(|p| !p.is_empty()) else { return };
    let elf = std::fs::read(path).unwrap();
    let want = gzip(&elf, "-6");
    assert_eq!(ours(&elf, usize::MAX / 4, 1 << 20), want);
    assert_eq!(ours(&elf, 20_000, 1 << 17), want);
}

/// gzip looks for no match after the window's last 262 bytes, which only shows when the input ends there: no slide comes first.
#[test]
fn matches_at_the_window_end() {
    // hex noise has no matches but the planted copy, which starts on either side of where the window nearly ends
    let mut r = Rng(5);
    let base: Vec<u8> = (0..90_000).map(|_| b"0123456789abcdef"[(r.next() % 16) as usize]).collect();
    for tail in [0usize, 300, 2000] {
        for at in 65_255..65_300usize {
            for (dist, len) in [(100usize, 40usize), (5000, 8), (20000, 40), (32000, 300)] {
                let mut d = base[..at].to_vec();
                d.extend_from_slice(&base[at - dist..at - dist + len]);
                d.extend_from_slice(&base[at + 1000..at + 1000 + tail]);
                assert_eq!(ours(&d, usize::MAX / 4, 1 << 22), gzip(&d, "-6"), "tail {tail}, copy at {at}, distance {dist}, length {len}");
            }
        }
    }
}

/// The same end, after one and two slides: totals within 262 bytes of the end of a window.
#[test]
fn inputs_that_end_near_the_end_of_a_window() {
    for end in [65_536usize, 98_304, 131_072, 163_840] {
        for n in (end - 300..end + 20).step_by(5) {
            let d = words(n, 99);
            assert_eq!(ours(&d, usize::MAX / 4, 1 << 22), gzip(&d, "-6"), "{n} bytes");
        }
    }
}

