use std::string::String;
use std::vec::Vec;

use crate::blob::{check, digest, find, Blob, CheckError, Location};
use crate::sdb::*;
use crate::sha256::{sha256, Sha256};

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| std::format!("{b:02x}")).collect()
}

fn w(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_be_bytes());
}

fn xstr(v: &mut Vec<u8>, s: &str) {
    w(v, s.len() as u32);
    v.extend_from_slice(s.as_bytes());
    v.resize(v.len().div_ceil(4) * 4, 0);
}

enum V {
    Int(i32),
    UShort(u16),
    Bool(u32),
    Str(&'static str),
    Float(f32),
    Double(f64),
    Ints(&'static [i32]),
    Strs(&'static [&'static str]),
}

/// Builds a container the way the format page lays it out; the directory is sorted by name.
fn build(syms: &[(&'static str, V)]) -> Vec<u8> {
    let mut f = Vec::new();
    w(&mut f, 4);
    f.extend_from_slice(b"sdb ");
    for x in [0, 1, 1, 1] {
        w(&mut f, x);
    }
    xstr(&mut f, "test producer");
    f.resize(24 + 4 + 100, 0);
    w(&mut f, syms.len() as u32);
    w(&mut f, 0);
    w(&mut f, 0); // directory offset, patched below
    w(&mut f, 0);
    assert_eq!(f.len(), 144);
    let mut entries = Vec::new();
    for (name, v) in syms {
        let at = f.len() as u32;
        let (ty, count) = match v {
            V::Int(x) => (TYPE_INT, { w(&mut f, *x as u32); 0 }),
            V::UShort(x) => (TYPE_USHORT, { w(&mut f, *x as u32); 0 }),
            V::Bool(x) => (TYPE_BOOL, { w(&mut f, *x); 0 }),
            V::Str(s) => (TYPE_STRING, { xstr(&mut f, s); 0 }),
            V::Float(x) => (TYPE_FLOAT, { w(&mut f, x.to_bits()); 0 }),
            V::Double(x) => (TYPE_DOUBLE, {
                f.extend_from_slice(&x.to_be_bytes());
                0
            }),
            V::Ints(xs) => (TYPE_INT, {
                w(&mut f, xs.len() as u32);
                xs.iter().for_each(|x| w(&mut f, *x as u32));
                xs.len() as u32
            }),
            V::Strs(xs) => (TYPE_STRING, {
                w(&mut f, xs.len() as u32);
                xs.iter().for_each(|x| xstr(&mut f, x));
                xs.len() as u32
            }),
        };
        entries.push((*name, ty, count, at));
    }
    entries.sort_by_key(|e| e.0);
    let dir = f.len() as u32;
    f[136..140].copy_from_slice(&dir.to_be_bytes());
    w(&mut f, entries.len() as u32);
    for (name, ty, count, at) in entries {
        xstr(&mut f, name);
        w(&mut f, ty);
        w(&mut f, count);
        w(&mut f, at);
    }
    f
}

fn sample() -> Vec<u8> {
    build(&[
        ("VTGHardwareName", V::Str("VTG1")),
        ("FieldsPerFrame", V::Int(-2)),
        ("FrameTab", V::UShort(0xbeef)),
        ("Interlaced", V::Bool(1)),
        ("Stereo", V::Bool(0)),
        ("Gamma", V::Float(2.5)),
        ("PixelClock", V::Double(135.0e6)),
        ("LineSeq", V::Ints(&[3, -4, 5])),
        ("Names", V::Strs(&["a", "bcde", ""])),
    ])
}

#[test]
fn sdb_round_trip() {
    let f = sample();
    let s = Sdb::open(&f).unwrap();
    assert_eq!(s.len(), 9);
    assert_eq!(s.format_version(), (0, 1));
    assert_eq!(s.data_version(), (1, 1));
    assert_eq!(s.string("VTGHardwareName"), Ok("VTG1"));
    assert_eq!(s.int("FieldsPerFrame"), Ok(-2));
    assert_eq!(s.ushort("FrameTab"), Ok(0xbeef));
    assert_eq!(s.bool("Interlaced"), Ok(true));
    assert_eq!(s.bool("Stereo"), Ok(false));
    assert_eq!(s.float("Gamma"), Ok(2.5));
    assert_eq!(s.double("PixelClock"), Ok(135.0e6));
    let seq = s.get("LineSeq").unwrap();
    assert_eq!(seq.count, 3);
    let ints: Vec<_> = s.elements(&seq).unwrap().map(|v| v.unwrap()).collect();
    assert_eq!(ints, [Value::Int(3), Value::Int(-4), Value::Int(5)]);
    let names = s.get("Names").unwrap();
    let strs: Vec<_> = s.elements(&names).unwrap().map(|v| v.unwrap()).collect();
    assert_eq!(strs, [Value::Str("a"), Value::Str("bcde"), Value::Str("")]);
}

#[test]
fn sdb_lookup_is_by_name_not_position() {
    // The same symbols written in another order land at other offsets and still resolve.
    let a = sample();
    let b = build(&[
        ("Names", V::Strs(&["a", "bcde", ""])),
        ("LineSeq", V::Ints(&[3, -4, 5])),
        ("PixelClock", V::Double(135.0e6)),
        ("Gamma", V::Float(2.5)),
        ("Stereo", V::Bool(0)),
        ("Interlaced", V::Bool(1)),
        ("FrameTab", V::UShort(0xbeef)),
        ("FieldsPerFrame", V::Int(-2)),
        ("VTGHardwareName", V::Str("VTG1")),
    ]);
    assert_ne!(a, b);
    let (sa, sb) = (Sdb::open(&a).unwrap(), Sdb::open(&b).unwrap());
    assert_eq!(sa.int("FieldsPerFrame"), sb.int("FieldsPerFrame"));
    assert_eq!(sa.string("VTGHardwareName"), sb.string("VTGHardwareName"));
    let names: Vec<_> = sa.symbols().map(|s| s.unwrap().name).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
}

#[test]
fn sdb_missing_and_wrong_type() {
    let f = sample();
    let s = Sdb::open(&f).unwrap();
    assert_eq!(s.int("Nope"), Err(SdbError::NotFound));
    assert_eq!(s.int("Gamma"), Err(SdbError::WrongType));
    assert_eq!(s.string("FieldsPerFrame"), Err(SdbError::WrongType));
    // An array is not a scalar.
    assert_eq!(s.int("LineSeq"), Err(SdbError::WrongType));
}

#[test]
fn sdb_rejects_values_the_type_cannot_hold() {
    let f = build(&[("B", V::Bool(2))]);
    assert_eq!(Sdb::open(&f).unwrap().bool("B"), Err(SdbError::BadValue));
    // The value word of a lone symbol sits right after the header.
    let mut g = build(&[("U", V::UShort(1))]);
    g[144..148].copy_from_slice(&0x1_0000u32.to_be_bytes());
    assert_eq!(Sdb::open(&g).unwrap().ushort("U"), Err(SdbError::BadValue));
    g[144..148].copy_from_slice(&0xffffu32.to_be_bytes());
    assert_eq!(Sdb::open(&g).unwrap().ushort("U"), Ok(0xffff));
}

#[test]
fn sdb_rejects_every_truncation() {
    let f = sample();
    for n in 0..f.len() {
        let cut = &f[..n];
        // The directory is the file's tail, so a cut file never opens.
        assert!(Sdb::open(cut).is_err(), "cut at {n}");
    }
}

#[test]
fn sdb_rejects_bad_header_and_offsets() {
    let f = sample();
    let mut bad = f.clone();
    bad[4..8].copy_from_slice(b"sdc ");
    assert_eq!(Sdb::open(&bad).err(), Some(SdbError::BadHeader));
    let mut bad = f.clone();
    bad[3] = 5;
    assert_eq!(Sdb::open(&bad).err(), Some(SdbError::BadHeader));

    // Directory offset: unaligned (the one-byte-high defect), inside the header, past the end.
    for dir in [u32::from_be_bytes(f[136..140].try_into().unwrap()) + 1, 8, f.len() as u32 + 4, u32::MAX] {
        let mut bad = f.clone();
        bad[136..140].copy_from_slice(&dir.to_be_bytes());
        assert_eq!(Sdb::open(&bad).err(), Some(SdbError::BadOffset), "dir {dir:#x}");
    }

    // A symbol count the file cannot hold.
    let mut bad = f.clone();
    bad[128..132].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_eq!(Sdb::open(&bad).err(), Some(SdbError::BadOffset));

    // A directory entry whose value offset is out of range or unaligned (the last word of the
    // file is the last entry's offset).
    let last = f.len() - 4;
    for off in [0u32, 100, f.len() as u32, u32::MAX, 147] {
        let mut bad = f.clone();
        bad[last..].copy_from_slice(&off.to_be_bytes());
        assert_eq!(Sdb::open(&bad).err(), Some(SdbError::BadOffset), "off {off:#x}");
    }

    // An array whose count word runs past the end.
    let mut bad = sample();
    let pat: Vec<u8> = [3u32, 4u32.wrapping_neg(), 5].iter().flat_map(|x| x.to_be_bytes()).collect();
    let at = bad.windows(12).position(|x| x == pat.as_slice()).unwrap() - 4;
    bad[at..at + 4].copy_from_slice(&0x7fff_ffffu32.to_be_bytes());
    let s = Sdb::open(&bad).unwrap();
    let sym = s.get("LineSeq").unwrap();
    assert_eq!(s.elements(&sym).err(), Some(SdbError::BadOffset));
}

#[test]
fn sdb_string_length_past_the_end() {
    let mut f = build(&[("S", V::Str("hello"))]);
    let at = f.windows(5).position(|x| x == b"hello").unwrap() - 4;
    f[at..at + 4].copy_from_slice(&u32::MAX.to_be_bytes());
    let s = Sdb::open(&f).unwrap();
    assert_eq!(s.string("S"), Err(SdbError::BadOffset));
}

#[test]
fn sha256_known_answers() {
    let cases: [(&[u8], &str); 4] = [
        (b"", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        (b"abc", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
        (
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
        ),
        (
            b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu",
            "cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1",
        ),
    ];
    for (msg, want) in cases {
        assert_eq!(hex(&sha256(msg)), want);
    }
    let mut h = Sha256::new();
    for _ in 0..10_000 {
        h.update(&[b'a'; 100]);
    }
    assert_eq!(hex(&h.finalize()), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
}

#[test]
fn sha256_chunking_does_not_change_the_digest() {
    // Lengths either side of the padding boundaries (55, 56, 63, 64, 65) in awkward chunks.
    let data: Vec<u8> = (0..300u32).map(|i| (i * 7 + 1) as u8).collect();
    for len in [0, 1, 54, 55, 56, 57, 63, 64, 65, 119, 120, 127, 128, 129, 300] {
        let want = sha256(&data[..len]);
        for chunk in [1, 3, 17, 64, 100] {
            let mut h = Sha256::new();
            data[..len].chunks(chunk).for_each(|c| h.update(c));
            assert_eq!(h.finalize(), want, "len {len} chunk {chunk}");
        }
    }
}

const GOOD: &[u8] = b"synthetic microcode image";

fn list() -> [Blob; 2] {
    [
        Blob {
            name: "ge.bin",
            size: GOOD.len() as u32,
            sha256: sha256(GOOD),
            location: Location::File("ucode\\ge.bin"),
        },
        Blob {
            name: "abc",
            size: 3,
            // The published vector, through the const parser.
            sha256: digest("BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"),
            location: Location::Arc(0x1000),
        },
    ]
}

#[test]
fn checker_accepts_the_listed_blob() {
    let l = list();
    assert_eq!(check(&l, "ge.bin", GOOD).unwrap().location, Location::File("ucode\\ge.bin"));
    assert_eq!(check(&l, "abc", b"abc").unwrap().location, Location::Arc(0x1000));
    assert_eq!(find(&l, "abc").unwrap().size, 3);
}

#[test]
fn checker_refuses_a_flipped_bit() {
    let l = list();
    for i in 0..GOOD.len() {
        for bit in 0..8 {
            let mut d = GOOD.to_vec();
            d[i] ^= 1 << bit;
            assert_eq!(check(&l, "ge.bin", &d), Err(CheckError::HashMismatch));
        }
    }
}

#[test]
fn checker_refuses_wrong_size_and_unlisted_names() {
    let l = list();
    assert_eq!(
        check(&l, "ge.bin", &GOOD[1..]),
        Err(CheckError::SizeMismatch { expected: GOOD.len() as u32, got: GOOD.len() - 1 })
    );
    assert_eq!(check(&l, "ge.bin", &[]), Err(CheckError::SizeMismatch { expected: GOOD.len() as u32, got: 0 }));
    assert_eq!(check(&l, "other.bin", GOOD), Err(CheckError::NotListed));
}
