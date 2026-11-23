//! The segment finder against what SGI's finder answered for the same
//! generated flash images (segment_expect.rs, recorded under Unicorn).

use sloader::hw::Hw;
use sloader::segment::{self, Window};

mod expect {
    include!("segment_expect.rs");
}

const BASE: u32 = 0x8001_0000;
const SIZE: usize = 0x2000;
const WINDOW: Window = Window { base: BASE, end: BASE + SIZE as u32, align: 0x100 };
const NAMES: [&[u8]; 3] = [b"post1", b"firmware", b"post"];

/// (name, offset, body words, damage)
type Spec = (&'static [u8], usize, usize, &'static str);

fn cases() -> Vec<(&'static str, Vec<Spec>)> {
    vec![
        ("good", vec![(b"post1", 0x200, 0x40, ""), (b"firmware", 0x400, 0x80, "")]),
        ("damaged-body-then-good-copy", vec![(b"post1", 0x200, 0x40, "body"), (b"post1", 0x800, 0x20, ""), (b"firmware", 0x400, 0x80, "")]),
        ("damaged-header", vec![(b"post1", 0x200, 0x40, "header"), (b"firmware", 0x400, 0x80, "")]),
        ("no-magic", vec![(b"post1", 0x200, 0x40, "magic"), (b"firmware", 0x400, 0x80, "")]),
        ("length-not-a-word-multiple", vec![(b"post1", 0x200, 0x40, "odd-length"), (b"firmware", 0x400, 0x80, "")]),
        ("empty-name-ends-the-list", vec![(b"post1", 0x200, 0x10, "empty-name"), (b"firmware", 0x400, 0x80, "")]),
        ("misaligned-segment", vec![(b"post1", 0x280, 0x40, ""), (b"firmware", 0x400, 0x80, "")]),
        ("name-prefixes", vec![(b"post", 0x200, 0x10, ""), (b"post11", 0x300, 0x10, ""), (b"post1", 0x400, 0x10, ""), (b"firmware", 0x600, 0x10, "")]),
        ("firmware-body-damaged", vec![(b"post1", 0x200, 0x40, ""), (b"firmware", 0x400, 0x80, "body")]),
        ("overlapping", vec![(b"post1", 0x200, 0x3f, ""), (b"firmware", 0x300, 0x3f, "")]),
        ("minimal-body", vec![(b"post1", 0x200, 1, ""), (b"firmware", 0x300, 1, "")]),
        ("runs-past-the-window", vec![(b"post1", 0x200, 0x40, ""), (b"firmware", 0x1f00, 0x100, "")]),
        ("empty-window", vec![]),
    ]
}

fn build(spec: &[Spec]) -> Vec<u8> {
    let mut img = vec![0u8; SIZE];
    for &(name, off, nwords, damage) in spec {
        let length = 0x40 + 4 * nwords + usize::from(damage == "odd-length");
        let mut seg = vec![0u8; 0x40 + 4 * nwords];
        seg[8..12].copy_from_slice(if damage == "magic" { b"BAD!" } else { b"SHDR" });
        seg[12..16].copy_from_slice(&(length as u32).to_be_bytes());
        seg[16] = if damage == "empty-name" { 0 } else { name.len() as u8 };
        seg[20..20 + name.len()].copy_from_slice(name);
        let mut sum = 0u32;
        for i in 0..nwords.saturating_sub(1) {
            let w = 0x0100_0193u32.wrapping_mul(i as u32 + 1).wrapping_add(off as u32);
            seg[0x40 + 4 * i..0x44 + 4 * i].copy_from_slice(&w.to_be_bytes());
            sum = sum.wrapping_add(w);
        }
        let last = 0x40 + 4 * (nwords - 1);
        seg[last..last + 4].copy_from_slice(&sum.wrapping_neg().to_be_bytes());
        let hsum = (0..15).fold(0u32, |a, i| a.wrapping_add(u32::from_be_bytes(seg[4 * i..4 * i + 4].try_into().unwrap())));
        seg[0x3c..0x40].copy_from_slice(&hsum.wrapping_neg().to_be_bytes());
        match damage {
            "header" => seg[0x20] ^= 1,
            "body" => seg[0x44] ^= 1,
            _ => {}
        }
        let n = seg.len().min(SIZE - off);
        img[off..off + n].copy_from_slice(&seg[..n]);
    }
    img
}

/// Flash as plain memory; reads past the image are zero.
struct Flash(Vec<u8>);

impl Flash {
    fn at(&self, a: u32) -> usize {
        a.wrapping_sub(BASE) as usize
    }
}

impl Hw for Flash {
    fn r8(&mut self, a: u32) -> u8 {
        self.0.get(self.at(a)).copied().unwrap_or(0)
    }
    fn r32(&mut self, a: u32) -> u32 {
        u32::from_be_bytes(core::array::from_fn(|i| self.r8(a + i as u32)))
    }
    fn w8(&mut self, _: u32, _: u8) {
        unreachable!()
    }
    fn w32(&mut self, _: u32, _: u32) {
        unreachable!()
    }
    fn call(&mut self, _: u32, _: u32, _: u32, _: i32) -> u32 {
        unreachable!()
    }
}

fn off(a: u32) -> u32 {
    if a == 0 { 0 } else { a - BASE }
}

#[test]
fn finder_answers_as_sgis_does() {
    for (name, spec) in cases() {
        let want = expect::EXPECT.iter().find(|e| e.case == name).unwrap();
        let mut flash = Flash(build(&spec));

        let mut chain = vec![];
        let mut cur = 0;
        loop {
            cur = segment::next_segment(&mut flash, &WINDOW, cur);
            chain.push(off(cur));
            if cur == 0 {
                break;
            }
        }
        assert_eq!(chain, want.chain, "{name}: segment chain");

        for (i, n) in NAMES.iter().enumerate() {
            let found = off(segment::find_segment(&mut flash, &WINDOW, n, 0));
            assert_eq!(found, want.find[i], "{name}: find_segment {:?}", core::str::from_utf8(n));
            let checked = off(segment::find_checked(&mut flash, &WINDOW, n));
            assert_eq!(checked, want.checked[i], "{name}: find_checked {:?}", core::str::from_utf8(n));
        }
    }
}
