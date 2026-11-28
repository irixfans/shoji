//! The formatter against answers recorded from SGI's under Unicorn, and the helpers on their own.

use firmware::libc_stdio::format::{
    format_engine, max_signed, min_signed, number_to_string, number_to_string_64, pad_and_emit_string, Args,
};

pub enum Arg {
    W(u32),
    D(u64),
    S(Option<&'static [u8]>),
    T(&'static [Row]),
}

pub struct Row {
    mask: u32,
    shift: i32,
    name: Option<&'static [u8]>,
    sub: Option<&'static [u8]>,
    vals: Option<&'static [(u32, &'static [u8])]>,
}

pub struct Vector {
    fmt: &'static [u8],
    args: &'static [Arg],
    out: &'static [u8],
}

include!("libc_stdio_vectors.in");

/// Arguments laid out as SGI's walker sees them: a virtual address that words round to 4 and
/// doublewords to 8, starting at slot parity `odd` (a printf reads from the second slot).
struct TestArgs {
    items: Vec<usize>,
    kinds: Vec<char>,
    next: usize,
    addr: usize,
}

fn leak(b: &[u8]) -> usize {
    let mut v = b.to_vec();
    v.push(0);
    Box::leak(v.into_boxed_slice()).as_ptr() as usize
}

fn opt_ptr(b: Option<&[u8]>) -> usize {
    b.map_or(0, leak)
}

fn table_words(rows: &[Row]) -> usize {
    let mut words: Vec<usize> = Vec::new();
    for r in rows {
        let vals = r.vals.map_or(0, |vs| {
            let mut e: Vec<usize> = Vec::new();
            for (v, n) in vs {
                e.push(*v as usize);
                e.push(leak(n));
            }
            e.push(0);
            e.push(0);
            Box::leak(e.into_boxed_slice()).as_ptr() as usize
        });
        words.extend([r.mask as usize, r.shift as u32 as usize, opt_ptr(r.name), opt_ptr(r.sub), vals]);
    }
    words.extend([0; 5]);
    Box::leak(words.into_boxed_slice()).as_ptr() as usize
}

impl TestArgs {
    fn new(args: &[Arg], odd: bool) -> Self {
        let mut items = Vec::new();
        let mut kinds = Vec::new();
        for a in args {
            match a {
                Arg::W(w) => {
                    items.push(*w as usize);
                    kinds.push('w');
                }
                Arg::D(d) => {
                    items.push(*d as usize);
                    kinds.push('d');
                }
                Arg::S(s) => {
                    items.push(opt_ptr(*s));
                    kinds.push('p');
                }
                Arg::T(t) => {
                    items.push(table_words(t));
                    kinds.push('p');
                }
            }
        }
        // 64-bit values are kept whole in `items`; usize is 64 bits on the test host.
        TestArgs { items, kinds, next: 0, addr: if odd { 4 } else { 0 } }
    }

    fn take(&mut self, kind: char) -> usize {
        assert_eq!(self.kinds[self.next], kind, "argument kind");
        self.next += 1;
        self.items[self.next - 1]
    }
}

impl Args for TestArgs {
    fn word(&mut self) -> u32 {
        self.addr = (self.addr + 3) & !3;
        self.addr += 4;
        self.take('w') as u32
    }

    fn dword(&mut self) -> u64 {
        self.addr = (self.addr + 7) & !7;
        self.addr += 8;
        self.take('d') as u64
    }

    fn pointer(&mut self) -> usize {
        self.addr = (self.addr + 3) & !3;
        self.addr += 4;
        self.take('p')
    }
}

fn format(fmt: &[u8], args: &mut dyn Args) -> Vec<u8> {
    let mut f = fmt.to_vec();
    f.push(0);
    let mut out = Vec::new();
    format_engine(&mut |c| out.push(c), f.as_ptr(), args);
    out
}

#[test]
fn formatter_matches_the_stock_answers() {
    for v in VECTORS {
        for odd in [false, true] {
            let mut args = TestArgs::new(v.args, odd);
            let got = format(v.fmt, &mut args);
            assert_eq!(got, v.out, "format {:?} (odd slot {odd}): got {:?}", String::from_utf8_lossy(v.fmt), String::from_utf8_lossy(&got));
        }
    }
}

fn digits(value: u32, base: i32) -> Vec<u8> {
    let mut buf = [0xaau8; 40];
    number_to_string(buf.as_mut_ptr(), value, base);
    buf[..buf.iter().position(|&b| b == 0).unwrap()].to_vec()
}

#[test]
fn number_to_string_signs_and_bases() {
    assert_eq!(digits(0, -10), b"0");
    assert_eq!(digits(0xffff_ffff, -10), b"-1");
    assert_eq!(digits(0xffff_ffff, 10), b"4294967295");
    assert_eq!(digits(255, 16), b"ff");
    assert_eq!(digits(8, 8), b"10");
    let mut buf = [0u8; 70];
    number_to_string_64(buf.as_mut_ptr(), u64::MAX, -16);
    assert_eq!(&buf[..3], b"-1\0");
    number_to_string_64(buf.as_mut_ptr(), 1 << 40, 10);
    assert_eq!(&buf[..14], b"1099511627776\0");
}

fn padded(s: Option<&[u8]>, width: i32, precision: i32, pad: u8) -> Vec<u8> {
    let owned = s.map(|b| [b, &[0][..]].concat());
    let mut out = Vec::new();
    let p = owned.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
    pad_and_emit_string(&mut |c| out.push(c), p, width, precision, pad);
    out
}

#[test]
fn padding_and_precision() {
    assert_eq!(padded(Some(b"ab"), 5, 0, b' '), b"   ab");
    assert_eq!(padded(Some(b"ab"), -5, 0, b'0'), b"ab000");
    assert_eq!(padded(Some(b"abcdef"), 4, 3, b' '), b" abc");
    assert_eq!(padded(None, 0, 0, b' '), b"<NULL>");
    assert_eq!(padded(Some(b"abc"), 2, 0, b' '), b"abc");
}

#[test]
fn min_and_max_are_signed() {
    assert_eq!(min_signed(-1, 1), -1);
    assert_eq!(max_signed(-1, 1), 1);
    assert_eq!(min_signed(3, 3), 3);
}
