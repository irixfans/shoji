//! Reads a Microsoft cabinet (`MSCF`) of one folder, stored or MSZIP: the `DISPLAY.IN_` kind of file on the NT 4.0 CD. A port of the method of zlib's `puff.c`.

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
    bit: u32,
    n: u32,
}

impl Bits<'_> {
    fn get(&mut self, need: u32) -> Result<u32, String> {
        while self.n < need {
            let b = *self.d.get(self.pos).ok_or("the compressed data ends early")?;
            self.pos += 1;
            self.bit |= (b as u32) << self.n;
            self.n += 8;
        }
        let v = self.bit & ((1u32 << need) - 1);
        self.bit >>= need;
        self.n -= need;
        Ok(v)
    }
}

/// A canonical Huffman code: how many codes of each length, and the symbols in code order.
struct Huff {
    count: [u16; 16],
    symbol: Vec<u16>,
}

impl Huff {
    fn new(lengths: &[u8]) -> Huff {
        let mut count = [0u16; 16];
        for &l in lengths {
            count[l as usize] += 1;
        }
        let mut offs = [0u16; 16];
        for i in 1..15 {
            offs[i + 1] = offs[i] + count[i];
        }
        let mut symbol = vec![0u16; lengths.len()];
        for (s, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbol[offs[l as usize] as usize] = s as u16;
                offs[l as usize] += 1;
            }
        }
        Huff { count, symbol }
    }

    fn decode(&self, b: &mut Bits) -> Result<u16, String> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= b.get(1)? as i32;
            let count = self.count[len] as i32;
            if code - count < first {
                return Ok(self.symbol[(index + (code - first)) as usize]);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("a bad Huffman code".into())
    }
}

const LBASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEXT: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DBASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DEXT: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

fn codes(b: &mut Bits, out: &mut Vec<u8>, lit: &Huff, dist: &Huff) -> Result<(), String> {
    loop {
        let sym = lit.decode(b)? as usize;
        match sym {
            0..=255 => out.push(sym as u8),
            256 => return Ok(()),
            257..=285 => {
                let s = sym - 257;
                let len = LBASE[s] as usize + b.get(LEXT[s] as u32)? as usize;
                let ds = dist.decode(b)? as usize;
                if ds >= 30 {
                    return Err("a bad distance code".into());
                }
                let d = DBASE[ds] as usize + b.get(DEXT[ds] as u32)? as usize;
                if d > out.len() {
                    return Err("a match reaches before the start of the data".into());
                }
                for _ in 0..len {
                    out.push(out[out.len() - d]);
                }
            }
            _ => return Err("a bad length code".into()),
        }
    }
}

/// The bytes of a raw DEFLATE stream appended to OUT, whose earlier contents are the window the stream may refer back to.
pub fn inflate(data: &[u8], out: &mut Vec<u8>) -> Result<(), String> {
    let mut b = Bits { d: data, pos: 0, bit: 0, n: 0 };
    loop {
        let last = b.get(1)?;
        match b.get(2)? {
            0 => {
                b.bit = 0;
                b.n = 0;
                let h = data.get(b.pos..b.pos + 4).ok_or("a stored block ends early")?;
                let len = u16::from_le_bytes([h[0], h[1]]) as usize;
                if len != !u16::from_le_bytes([h[2], h[3]]) as usize & 0xffff {
                    return Err("a stored block's length check fails".into());
                }
                out.extend_from_slice(data.get(b.pos + 4..b.pos + 4 + len).ok_or("a stored block ends early")?);
                b.pos += 4 + len;
            }
            1 => {
                let mut l = [8u8; 288];
                l[144..256].fill(9);
                l[256..280].fill(7);
                codes(&mut b, out, &Huff::new(&l), &Huff::new(&[5u8; 30]))?;
            }
            2 => {
                let (nlen, ndist, ncode) = (b.get(5)? as usize + 257, b.get(5)? as usize + 1, b.get(4)? as usize + 4);
                const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                let mut lens = [0u8; 320];
                for &o in ORDER.iter().take(ncode) {
                    lens[o] = b.get(3)? as u8;
                }
                let cl = Huff::new(&lens[..19]);
                let mut lens = [0u8; 320];
                let mut i = 0;
                while i < nlen + ndist {
                    let sym = cl.decode(&mut b)?;
                    if sym < 16 {
                        lens[i] = sym as u8;
                        i += 1;
                        continue;
                    }
                    let (prev, rep) = match sym {
                        16 if i > 0 => (lens[i - 1], 3 + b.get(2)? as usize),
                        16 => return Err("a repeat with nothing before it".into()),
                        17 => (0, 3 + b.get(3)? as usize),
                        _ => (0, 11 + b.get(7)? as usize),
                    };
                    if i + rep > nlen + ndist {
                        return Err("too many code lengths".into());
                    }
                    lens[i..i + rep].fill(prev);
                    i += rep;
                }
                codes(&mut b, out, &Huff::new(&lens[..nlen]), &Huff::new(&lens[nlen..nlen + ndist]))?;
            }
            _ => return Err("a bad block type".into()),
        }
        if last == 1 {
            return Ok(());
        }
    }
}

fn le16(b: &[u8], at: usize) -> Result<usize, String> {
    Ok(u16::from_le_bytes(b.get(at..at + 2).ok_or("the cabinet ends early")?.try_into().unwrap()) as usize)
}

fn le32(b: &[u8], at: usize) -> Result<usize, String> {
    Ok(u32::from_le_bytes(b.get(at..at + 4).ok_or("the cabinet ends early")?.try_into().unwrap()) as usize)
}

/// The files of a one-folder cabinet, as (name, bytes). MSZIP blocks each keep the previous 32 KiB of output as their dictionary.
pub fn expand(cab: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    if cab.get(..4) != Some(b"MSCF") {
        return Err("not a cabinet (no MSCF)".into());
    }
    let (coff_files, nfolders, nfiles, flags) = (le32(cab, 16)?, le16(cab, 26)?, le16(cab, 28)?, le16(cab, 30)?);
    if nfolders != 1 || flags & 7 != 0 {
        return Err(format!("{nfolders} folders and flags {flags:#x}: only a plain one-folder cabinet is read"));
    }
    let (data_off, nblocks, method) = (le32(cab, 36)?, le16(cab, 40)?, le16(cab, 42)? & 0xf);
    let mut out: Vec<u8> = vec![];
    let mut p = data_off;
    for _ in 0..nblocks {
        let (cb, cu) = (le16(cab, p + 4)?, le16(cab, p + 6)?);
        let blk = cab.get(p + 8..p + 8 + cb).ok_or("a data block ends early")?;
        let start = out.len();
        match method {
            0 => out.extend_from_slice(blk),
            1 => {
                if blk.get(..2) != Some(b"CK") {
                    return Err("an MSZIP block does not start with CK".into());
                }
                // the dictionary is the earlier output: inflate appends after it and a match may reach back into it
                inflate(&blk[2..], &mut out)?;
            }
            m => return Err(format!("compression type {m} is not read (stored and MSZIP are)")),
        }
        if out.len() - start != cu {
            return Err(format!("a block holds {} bytes, not the {cu} its header says", out.len() - start));
        }
        p += 8 + cb;
    }
    let mut files = vec![];
    let mut q = coff_files;
    for _ in 0..nfiles {
        let (size, off) = (le32(cab, q)?, le32(cab, q + 4)?);
        let name_at = q + 16;
        let end = cab[name_at..].iter().position(|&c| c == 0).ok_or("a file name is not terminated")?;
        let name = String::from_utf8_lossy(&cab[name_at..name_at + end]).into_owned();
        files.push((name, out.get(off..off + size).ok_or("a file reaches past the folder's data")?.to_vec()));
        q = name_at + end + 1;
    }
    Ok(files)
}
