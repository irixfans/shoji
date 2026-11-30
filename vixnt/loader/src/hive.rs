//! A read-only registry hive reader over memory, from the public regf format (a base block, then bins of cells). It allocates
//! nothing and a bad offset is an error, not a panic.

const BIN: usize = 0x1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bad;

pub type Res<T> = Result<T, Bad>;

fn le16(b: &[u8], o: usize) -> Res<u32> {
    let s = b.get(o..o.checked_add(2).ok_or(Bad)?).ok_or(Bad)?;
    Ok(u32::from(u16::from_le_bytes([s[0], s[1]])))
}

fn le32(b: &[u8], o: usize) -> Res<u32> {
    let s = b.get(o..o.checked_add(4).ok_or(Bad)?).ok_or(Bad)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

pub const REG_SZ: u32 = 1;
pub const REG_EXPAND_SZ: u32 = 2;
pub const REG_DWORD: u32 = 4;

/// Forget the volatile subkeys the file still names: in every key node the count is zeroed and the list cell set to nil, as the
/// shipped loader leaves a hive it hands to the kernel. Returns how many nodes were changed.
pub fn clear_volatile(d: &mut [u8]) -> Res<u32> {
    let mut changed = 0;
    let mut bin = BIN;
    // The base block counts the bins; XP leaves zero slack after them when it grows the file.
    let limit = BIN.saturating_add(le32(d, 0x28)? as usize).min(d.len());
    while bin + 0x20 <= limit {
        if d.get(bin..bin + 4) != Some(b"hbin") {
            return Err(Bad);
        }
        let end = bin + le32(d, bin + 8)? as usize;
        let mut cell = bin + 0x20;
        while cell + 8 <= end.min(d.len()) {
            let size = le32(d, cell)? as i32;
            if size == 0 {
                return Err(Bad);
            }
            if size < 0 && d.get(cell + 4..cell + 6) == Some(b"nk") && cell + 4 + 0x24 <= d.len() {
                let at = cell + 4;
                if le32(d, at + 0x18)? != 0 || le32(d, at + 0x20)? != u32::MAX {
                    d[at + 0x18..at + 0x1c].fill(0);
                    d[at + 0x20..at + 0x24].fill(0xff);
                    changed += 1;
                }
            }
            cell += size.unsigned_abs() as usize;
        }
        if end <= bin {
            return Err(Bad);
        }
        bin = end;
    }
    Ok(changed)
}

#[derive(Clone, Copy)]
pub struct Hive<'a> {
    d: &'a [u8],
    root: u32,
}

/// A key node's offset.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Key(u32);

/// A value's type and data (the bytes as stored, a string with its terminator).
#[derive(Clone, Copy)]
pub struct Value<'a> {
    pub kind: u32,
    pub data: &'a [u8],
}

impl Value<'_> {
    pub fn dword(&self) -> Option<u32> {
        (self.kind == REG_DWORD && self.data.len() >= 4).then(|| u32::from_le_bytes([self.data[0], self.data[1], self.data[2], self.data[3]]))
    }

    /// The UTF-16 string's characters, up to the first NUL, as ASCII bytes written into `out`; `None` if it holds a character above 0x7f
    /// or does not fit.
    pub fn ascii<'o>(&self, out: &'o mut [u8]) -> Option<&'o [u8]> {
        if !matches!(self.kind, REG_SZ | REG_EXPAND_SZ) {
            return None;
        }
        let mut n = 0;
        for c in self.data.chunks_exact(2) {
            if c == [0, 0] {
                break;
            }
            if c[1] != 0 || c[0] >= 0x80 || n == out.len() {
                return None;
            }
            out[n] = c[0];
            n += 1;
        }
        Some(&out[..n])
    }
}

impl<'a> Hive<'a> {
    /// Check the base block (signature, equal sequence numbers: a hive with a pending log is not applied here) and find the root.
    pub fn open(d: &'a [u8]) -> Res<Self> {
        if d.get(..4) != Some(b"regf") || le32(d, 4)? != le32(d, 8)? {
            return Err(Bad);
        }
        Ok(Hive { d, root: le32(d, 0x24)? })
    }

    pub fn root(&self) -> Key {
        Key(self.root)
    }

    /// The data of the cell at `off`, from its first byte to the end of the hive (callers take what they need).
    fn cell(&self, off: u32) -> Res<&'a [u8]> {
        self.d.get(BIN.checked_add(off as usize).ok_or(Bad)?.checked_add(4).ok_or(Bad)?..).ok_or(Bad)
    }

    fn nk(&self, k: Key) -> Res<&'a [u8]> {
        let c = self.cell(k.0)?;
        if c.get(..2) != Some(b"nk") { Err(Bad) } else { Ok(c) }
    }

    /// The key's name as stored (ASCII when the key says so, else UTF-16) written to `out` as ASCII.
    pub fn name<'o>(&self, k: Key, out: &'o mut [u8]) -> Res<&'o [u8]> {
        let c = self.nk(k)?;
        let (flags, len) = (le16(c, 2)?, le16(c, 0x48)? as usize);
        let raw = c.get(0x4c..0x4c + len).ok_or(Bad)?;
        let mut n = 0;
        if flags & 0x20 != 0 {
            let dst = out.get_mut(..len).ok_or(Bad)?;
            dst.copy_from_slice(raw);
            n = len;
        } else {
            for p in raw.chunks_exact(2) {
                *out.get_mut(n).ok_or(Bad)? = if p[1] == 0 { p[0] } else { b'?' };
                n += 1;
            }
        }
        Ok(&out[..n])
    }

    fn sub_offsets(&self, list: u32, f: &mut dyn FnMut(u32) -> Res<bool>) -> Res<bool> {
        let c = self.cell(list)?;
        let n = le16(c, 2)? as usize;
        match c.get(..2) {
            Some(b"lf") | Some(b"lh") => {
                for i in 0..n {
                    if f(le32(c, 4 + 8 * i)?)? {
                        return Ok(true);
                    }
                }
            }
            Some(b"li") => {
                for i in 0..n {
                    if f(le32(c, 4 + 4 * i)?)? {
                        return Ok(true);
                    }
                }
            }
            Some(b"ri") => {
                for i in 0..n {
                    if self.sub_offsets(le32(c, 4 + 4 * i)?, f)? {
                        return Ok(true);
                    }
                }
            }
            _ => return Err(Bad),
        }
        Ok(false)
    }

    /// Call `f` on each subkey in the hive's order; it returns true to stop.
    pub fn each_sub(&self, k: Key, mut f: impl FnMut(Key) -> Res<bool>) -> Res<()> {
        let c = self.nk(k)?;
        if le32(c, 0x14)? == 0 {
            return Ok(());
        }
        self.sub_offsets(le32(c, 0x1c)?, &mut |o| f(Key(o)))?;
        Ok(())
    }

    /// The subkey called `name` (case does not matter).
    pub fn sub(&self, k: Key, name: &[u8]) -> Res<Option<Key>> {
        let mut found = None;
        self.each_sub(k, |s| {
            let mut buf = [0u8; 64];
            if self.name(s, &mut buf)?.eq_ignore_ascii_case(name) {
                found = Some(s);
            }
            Ok(found.is_some())
        })?;
        Ok(found)
    }

    /// A key by path of backslash-separated names from `start`.
    pub fn path(&self, start: Key, path: &[u8]) -> Res<Option<Key>> {
        let mut k = start;
        for part in path.split(|&c| c == b'\\').filter(|p| !p.is_empty()) {
            match self.sub(k, part)? {
                Some(s) => k = s,
                None => return Ok(None),
            }
        }
        Ok(Some(k))
    }

    /// Call `f(name, value)` for each value of `k`; `f` returns true to stop.
    pub fn each_value(&self, k: Key, mut f: impl FnMut(&[u8], Value<'a>) -> Res<bool>) -> Res<()> {
        let c = self.nk(k)?;
        let n = le32(c, 0x24)? as usize;
        if n == 0 {
            return Ok(());
        }
        let list = self.cell(le32(c, 0x28)?)?;
        for i in 0..n {
            let v = self.cell(le32(list, 4 * i)?)?;
            if v.get(..2) != Some(b"vk") {
                return Err(Bad);
            }
            let (nl, len, off, kind, flags) = (le16(v, 2)? as usize, le32(v, 4)?, le32(v, 8)?, le32(v, 0xc)?, le16(v, 0x10)?);
            let raw = v.get(0x14..0x14 + nl).ok_or(Bad)?;
            let mut nbuf = [0u8; 64];
            let name: &[u8] = if flags & 1 != 0 {
                nbuf.get_mut(..nl).ok_or(Bad)?.copy_from_slice(raw);
                &nbuf[..nl]
            } else {
                for (i, p) in raw.chunks_exact(2).enumerate() {
                    *nbuf.get_mut(i).ok_or(Bad)? = p[0];
                }
                &nbuf[..nl / 2]
            };
            // the high bit of the length says the data is stored in the offset field itself
            let n = (len & 0x7fff_ffff) as usize;
            let data: &[u8] = if len & 0x8000_0000 != 0 {
                self.d.get(BIN + 8 + 0xc - 0xc..).and_then(|_| v.get(8..8 + n.min(4))).ok_or(Bad)?
            } else {
                self.cell(off)?.get(..n).ok_or(Bad)?
            };
            if f(name, Value { kind, data })? {
                break;
            }
        }
        Ok(())
    }

    /// The value called `name` (case does not matter).
    pub fn value(&self, k: Key, name: &[u8]) -> Res<Option<Value<'a>>> {
        let mut found = None;
        self.each_value(k, |n, v| {
            if n.eq_ignore_ascii_case(name) {
                found = Some(v);
            }
            Ok(found.is_some())
        })?;
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hive of one bin holding one key node with a volatile subkey list and a free cell, then `slack` zero bytes the base block does not count.
    fn hive(slack: usize) -> Vec<u8> {
        let mut d = vec![0u8; BIN * 2 + slack];
        d[..4].copy_from_slice(b"regf");
        d[0x28..0x2c].copy_from_slice(&(BIN as u32).to_le_bytes());
        d[BIN..BIN + 4].copy_from_slice(b"hbin");
        d[BIN + 8..BIN + 12].copy_from_slice(&(BIN as u32).to_le_bytes());
        let cell = BIN + 0x20;
        d[cell..cell + 4].copy_from_slice(&(-0x60i32).to_le_bytes());
        d[cell + 4..cell + 6].copy_from_slice(b"nk");
        d[cell + 4 + 0x18..cell + 4 + 0x1c].copy_from_slice(&2u32.to_le_bytes());
        d[cell + 4 + 0x20..cell + 4 + 0x24].copy_from_slice(&0x40u32.to_le_bytes());
        // a free cell for the rest of the bin
        d[cell + 0x60..cell + 0x64].copy_from_slice(&((BIN - 0x20 - 0x60) as u32).to_le_bytes());
        d
    }

    #[test]
    fn clears_volatile_in_the_bins() {
        let mut d = hive(0);
        assert_eq!(clear_volatile(&mut d), Ok(1));
        assert_eq!(le32(&d, BIN + 0x24 + 0x18), Ok(0));
        assert_eq!(le32(&d, BIN + 0x24 + 0x20), Ok(u32::MAX));
    }

    /// XP leaves no hbin signature after the bins when it grows the file, only zeros.
    #[test]
    fn stops_at_the_bins_length_not_the_end_of_the_file() {
        let mut d = hive(0x1000);
        assert_eq!(clear_volatile(&mut d), Ok(1));
        assert!(d[BIN * 2..].iter().all(|&b| b == 0));
    }
}
