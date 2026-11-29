//! The SDB container: big-endian XDR, magic `sdb `, a symbol directory that a reader searches
//! by name. Offsets differ per file, so nothing is ever read by position. Layout from the kudzu
//! repository's `software/video/video-format-files.md`; board meaning of the names is not here.

const MAGIC: &[u8; 4] = b"sdb ";
/// The fixed header; values start after it.
const HEADER_LEN: usize = 144;
const COUNT_AT: usize = 128;
const DIR_AT: usize = 136;
/// A directory entry with an empty name: length, type, element count, offset.
const MIN_ENTRY: usize = 16;

pub const TYPE_INT: u32 = 2;
pub const TYPE_USHORT: u32 = 7;
pub const TYPE_BOOL: u32 = 10;
pub const TYPE_STRING: u32 = 15;
pub const TYPE_FLOAT: u32 = 16;
pub const TYPE_DOUBLE: u32 = 17;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SdbError {
    /// Shorter than the header, or the magic is wrong.
    BadHeader,
    /// An offset, length or count points outside the file or is not word aligned.
    BadOffset,
    NotFound,
    /// The symbol has another type than the getter asked for.
    WrongType,
    /// A value the type cannot hold (a bool above 1, a `u_short` above 16 bits, bad UTF-8).
    BadValue,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value<'a> {
    Int(i32),
    UShort(u16),
    Bool(bool),
    Str(&'a str),
    Float(f32),
    Double(f64),
}

/// A directory entry. `count` is 0 for a scalar.
#[derive(Debug, Clone, Copy)]
pub struct Symbol<'a> {
    pub name: &'a str,
    pub ty: u32,
    pub count: u32,
    offset: usize,
}

#[derive(Clone, Copy)]
pub struct Sdb<'a> {
    data: &'a [u8],
    count: usize,
    dir: usize,
}

fn word(data: &[u8], at: usize) -> Result<u32, SdbError> {
    let b = at.checked_add(4).and_then(|e| data.get(at..e)).ok_or(SdbError::BadOffset)?;
    Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn pad4(n: usize) -> Result<usize, SdbError> {
    n.checked_add(3).map(|v| v & !3).ok_or(SdbError::BadOffset)
}

fn str_at(data: &[u8], at: usize) -> Result<(&str, usize), SdbError> {
    let len = word(data, at)? as usize;
    let start = at + 4;
    let end = start.checked_add(len).ok_or(SdbError::BadOffset)?;
    let next = start.checked_add(pad4(len)?).ok_or(SdbError::BadOffset)?;
    if next > data.len() {
        return Err(SdbError::BadOffset);
    }
    let s = core::str::from_utf8(&data[start..end]).map_err(|_| SdbError::BadValue)?;
    Ok((s, next))
}

impl<'a> Sdb<'a> {
    /// Checks the magic and that every directory entry lies inside the file.
    pub fn open(data: &'a [u8]) -> Result<Self, SdbError> {
        if data.len() < HEADER_LEN || word(data, 0)? != 4 || &data[4..8] != MAGIC {
            return Err(SdbError::BadHeader);
        }
        let count = word(data, COUNT_AT)? as usize;
        let dir = word(data, DIR_AT)? as usize;
        if dir % 4 != 0 || dir < HEADER_LEN || dir > data.len() {
            return Err(SdbError::BadOffset);
        }
        // The directory repeats the count, then holds that many entries.
        if word(data, dir)? as usize != count || (data.len() - dir - 4) / MIN_ENTRY < count {
            return Err(SdbError::BadOffset);
        }
        let sdb = Sdb { data, count, dir: dir + 4 };
        // Walk it once so a cut or damaged directory fails here, not on a later lookup.
        sdb.symbols().try_for_each(|s| s.map(drop))?;
        Ok(sdb)
    }

    /// (major, minor) of the container format.
    pub fn format_version(&self) -> (u32, u32) {
        (word(self.data, 8).unwrap_or(0), word(self.data, 12).unwrap_or(0))
    }

    /// (major, minor) of the data the producer wrote.
    pub fn data_version(&self) -> (u32, u32) {
        (word(self.data, 16).unwrap_or(0), word(self.data, 20).unwrap_or(0))
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Every symbol in directory order.
    pub fn symbols(&self) -> Symbols<'a> {
        Symbols { data: self.data, at: self.dir, left: self.count }
    }

    /// Finds `name`. Linear: entries are variable length and files hold a few hundred.
    pub fn get(&self, name: &str) -> Result<Symbol<'a>, SdbError> {
        for s in self.symbols() {
            let s = s?;
            if s.name == name {
                return Ok(s);
            }
        }
        Err(SdbError::NotFound)
    }

    fn typed(&self, name: &str, ty: u32) -> Result<Value<'a>, SdbError> {
        let s = self.get(name)?;
        if s.ty != ty {
            return Err(SdbError::WrongType);
        }
        if s.count != 0 {
            return Err(SdbError::WrongType);
        }
        self.value(&s)
    }

    pub fn int(&self, name: &str) -> Result<i32, SdbError> {
        match self.typed(name, TYPE_INT)? {
            Value::Int(v) => Ok(v),
            _ => Err(SdbError::WrongType),
        }
    }

    pub fn ushort(&self, name: &str) -> Result<u16, SdbError> {
        match self.typed(name, TYPE_USHORT)? {
            Value::UShort(v) => Ok(v),
            _ => Err(SdbError::WrongType),
        }
    }

    pub fn bool(&self, name: &str) -> Result<bool, SdbError> {
        match self.typed(name, TYPE_BOOL)? {
            Value::Bool(v) => Ok(v),
            _ => Err(SdbError::WrongType),
        }
    }

    pub fn string(&self, name: &str) -> Result<&'a str, SdbError> {
        match self.typed(name, TYPE_STRING)? {
            Value::Str(v) => Ok(v),
            _ => Err(SdbError::WrongType),
        }
    }

    pub fn float(&self, name: &str) -> Result<f32, SdbError> {
        match self.typed(name, TYPE_FLOAT)? {
            Value::Float(v) => Ok(v),
            _ => Err(SdbError::WrongType),
        }
    }

    pub fn double(&self, name: &str) -> Result<f64, SdbError> {
        match self.typed(name, TYPE_DOUBLE)? {
            Value::Double(v) => Ok(v),
            _ => Err(SdbError::WrongType),
        }
    }

    /// The elements of an array symbol, decoded one at a time. A scalar yields its one value.
    pub fn elements(&self, s: &Symbol<'a>) -> Result<Elements<'a>, SdbError> {
        let (at, left) = if s.count == 0 {
            (s.offset, 1)
        } else {
            let n = word(self.data, s.offset)? as usize;
            // Every element takes at least a word, so a count past the file is a lie.
            if n > (self.data.len() - s.offset) / 4 {
                return Err(SdbError::BadOffset);
            }
            (s.offset + 4, n)
        };
        Ok(Elements { data: self.data, ty: s.ty, at, left })
    }

    /// The scalar value of `s`; an array symbol returns its first element.
    pub fn value(&self, s: &Symbol<'a>) -> Result<Value<'a>, SdbError> {
        self.elements(s)?.next().ok_or(SdbError::BadValue)?
    }
}

pub struct Symbols<'a> {
    data: &'a [u8],
    at: usize,
    left: usize,
}

impl<'a> Iterator for Symbols<'a> {
    type Item = Result<Symbol<'a>, SdbError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        let r = self.entry();
        if r.is_err() {
            self.left = 0;
        }
        Some(r)
    }
}

impl<'a> Symbols<'a> {
    fn entry(&mut self) -> Result<Symbol<'a>, SdbError> {
        let d = self.data;
        let (name, at) = str_at(d, self.at)?;
        let ty = word(d, at)?;
        let count = word(d, at + 4)?;
        let offset = word(d, at + 8)? as usize;
        if offset % 4 != 0 || offset < HEADER_LEN || offset >= d.len() {
            return Err(SdbError::BadOffset);
        }
        self.at = at + 12;
        Ok(Symbol { name, ty, count, offset })
    }
}

pub struct Elements<'a> {
    data: &'a [u8],
    ty: u32,
    at: usize,
    left: usize,
}

impl<'a> Iterator for Elements<'a> {
    type Item = Result<Value<'a>, SdbError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        let r = self.decode();
        if r.is_err() {
            self.left = 0;
        }
        Some(r)
    }
}

impl<'a> Elements<'a> {
    fn decode(&mut self) -> Result<Value<'a>, SdbError> {
        let d = self.data;
        let at = self.at;
        let v = match self.ty {
            TYPE_INT => {
                self.at += 4;
                Value::Int(word(d, at)? as i32)
            }
            TYPE_USHORT => {
                self.at += 4;
                Value::UShort(u16::try_from(word(d, at)?).map_err(|_| SdbError::BadValue)?)
            }
            TYPE_BOOL => {
                self.at += 4;
                match word(d, at)? {
                    0 => Value::Bool(false),
                    1 => Value::Bool(true),
                    _ => return Err(SdbError::BadValue),
                }
            }
            TYPE_FLOAT => {
                self.at += 4;
                Value::Float(f32::from_bits(word(d, at)?))
            }
            TYPE_DOUBLE => {
                self.at += 8;
                let hi = word(d, at)? as u64;
                let lo = word(d, at + 4)? as u64;
                Value::Double(f64::from_bits(hi << 32 | lo))
            }
            TYPE_STRING => {
                let (s, next) = str_at(d, at)?;
                self.at = next;
                Value::Str(s)
            }
            _ => return Err(SdbError::WrongType),
        };
        Ok(v)
    }
}
