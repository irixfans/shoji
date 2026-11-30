//! PE32 images, from the published PE/COFF format: headers, mapping, base relocations, exports and imports. It works on byte
//! slices, allocates nothing and returns an `Err` for a malformed table (a panic would hang the loader).
use crate::arc;

const MACHINE_I386: u32 = 0x14c;
const OPT_MAGIC_PE32: u32 = 0x10b;
/// Section reads are cut into pieces this size, so one PROM `Read` is never huge.
const CHUNK: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    NotPe,
    NotI386,
    Headers,
    Section,
    Table,
    Reloc,
    /// A move was needed and the image has no relocations.
    NoRelocs,
    /// The file read failed, with the ARC status.
    Read(u32),
}

impl Error {
    pub fn as_str(&self) -> &'static str {
        match self {
            Error::NotPe => "not a PE32 file",
            Error::NotI386 => "not an i386 image",
            Error::Headers => "headers do not fit",
            Error::Section => "a section lies outside the image",
            Error::Table => "a table lies outside the image",
            Error::Reloc => "unsupported or bad relocation",
            Error::NoRelocs => "image must move and has no relocations",
            Error::Read(_) => "read failed",
        }
    }
}

fn le16(b: &[u8], o: usize) -> Result<u32, Error> {
    let s = b.get(o..).and_then(|s| s.get(..2)).ok_or(Error::Table)?;
    Ok(u32::from(u16::from_le_bytes([s[0], s[1]])))
}

fn le32(b: &[u8], o: usize) -> Result<u32, Error> {
    let s = b.get(o..).and_then(|s| s.get(..4)).ok_or(Error::Table)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn put32(b: &mut [u8], o: usize, v: u32) -> Result<(), Error> {
    b.get_mut(o..).and_then(|s| s.get_mut(..4)).ok_or(Error::Table)?.copy_from_slice(&v.to_le_bytes());
    Ok(())
}

/// The NUL-terminated string at `o`.
fn cstr(b: &[u8], o: usize) -> Result<&[u8], Error> {
    let s = b.get(o..).ok_or(Error::Table)?;
    Ok(&s[..s.iter().position(|&c| c == 0).ok_or(Error::Table)?])
}

/// What the headers say. `parse` reads it from a file's first bytes or from a mapped image: the headers sit at the same place.
#[derive(Clone, Copy)]
pub struct Info {
    pub image_base: u32,
    pub size_of_image: u32,
    pub size_of_headers: u32,
    pub entry: u32,
    /// The optional header's checksum field, which the kernel's module list carries.
    pub checksum: u32,
    /// MajorOperatingSystemVersion and MinorOperatingSystemVersion: the version the image is for (5.0 for Windows 2000).
    pub os_version: (u32, u32),
    pub sections: u32,
    section_table: usize,
    export: (u32, u32),
    import: (u32, u32),
    reloc: (u32, u32),
}

struct Section {
    va: u32,
    vsize: u32,
    raw_size: u32,
    raw_ptr: u32,
}

pub fn parse(b: &[u8]) -> Result<Info, Error> {
    if b.get(..2) != Some(b"MZ") {
        return Err(Error::NotPe);
    }
    let pe = le32(b, 0x3c).map_err(|_| Error::NotPe)? as usize;
    if b.get(pe..pe + 4) != Some(b"PE\0\0") {
        return Err(Error::NotPe);
    }
    if le16(b, pe + 4)? != MACHINE_I386 {
        return Err(Error::NotI386);
    }
    let (sections, opt_size, o) = (le16(b, pe + 6)?, le16(b, pe + 20)? as usize, pe + 24);
    if le16(b, o)? != OPT_MAGIC_PE32 || opt_size < 96 {
        return Err(Error::NotPe);
    }
    let dir = |i: usize| -> Result<(u32, u32), Error> {
        let n = le32(b, o + 92)? as usize;
        if i < n && 96 + 8 * (i + 1) <= opt_size { Ok((le32(b, o + 96 + 8 * i)?, le32(b, o + 100 + 8 * i)?)) } else { Ok((0, 0)) }
    };
    let info = Info {
        image_base: le32(b, o + 28)?,
        size_of_image: le32(b, o + 56)?,
        size_of_headers: le32(b, o + 60)?,
        entry: le32(b, o + 16)?,
        checksum: le32(b, o + 64)?,
        os_version: (le16(b, o + 40)?, le16(b, o + 42)?),
        sections,
        section_table: o + opt_size,
        export: dir(0)?,
        import: dir(1)?,
        reloc: dir(5)?,
    };
    if b.len() < info.section_table + 40 * sections as usize || info.size_of_headers as usize > b.len() {
        return Err(Error::Headers);
    }
    Ok(info)
}

impl Info {
    fn section(&self, b: &[u8], i: u32) -> Result<Section, Error> {
        let q = self.section_table + 40 * i as usize;
        Ok(Section { vsize: le32(b, q + 8)?, va: le32(b, q + 12)?, raw_size: le32(b, q + 16)?, raw_ptr: le32(b, q + 20)? })
    }
}

/// Copy the file into `image` (zeroed first): the headers from `head`, the file's first bytes, and each section through `read(offset, buf)`,
/// which must fill `buf`. A section takes the smaller of its raw and virtual size (raw if the virtual size is 0).
pub fn map(info: &Info, head: &[u8], image: &mut [u8], mut read: impl FnMut(u64, &mut [u8]) -> Result<usize, u32>) -> Result<(), Error> {
    let total = info.size_of_image as usize;
    if image.len() < total || info.size_of_headers > info.size_of_image {
        return Err(Error::Section);
    }
    image.fill(0);
    image[..info.size_of_headers as usize].copy_from_slice(&head[..info.size_of_headers as usize]);
    for i in 0..info.sections {
        let s = info.section(head, i)?;
        let n = if s.vsize != 0 { s.raw_size.min(s.vsize) } else { s.raw_size } as usize;
        let va = s.va as usize;
        if va.checked_add(n).is_none_or(|end| end > total) {
            return Err(Error::Section);
        }
        let mut off = 0;
        while off < n {
            let want = CHUNK.min(n - off);
            match read(u64::from(s.raw_ptr) + off as u64, &mut image[va + off..va + off + want]) {
                Ok(got) if got == want => off += want,
                Ok(_) => return Err(Error::Read(arc::EIO)),
                Err(e) => return Err(Error::Read(e)),
            }
        }
    }
    Ok(())
}

/// Add `delta` to every HIGHLOW base relocation; returns how many were applied. Padding entries are skipped and any other
/// type is an error (i386 images use no other).
pub fn relocate(info: &Info, image: &mut [u8], delta: u32) -> Result<u32, Error> {
    let (rva, size) = info.reloc;
    if delta == 0 {
        return Ok(0);
    }
    if rva == 0 {
        return Err(Error::NoRelocs);
    }
    let (mut o, end, mut n) = (rva as usize, rva as usize + size as usize, 0);
    while o + 8 <= end {
        let (page, block) = (le32(image, o)? as usize, le32(image, o + 4)? as usize);
        if block < 8 || o + block > end {
            return Err(Error::Reloc);
        }
        for i in (8..block).step_by(2) {
            let e = le16(image, o + i)?;
            match e >> 12 {
                0 => {}
                3 => {
                    let at = page + (e & 0xfff) as usize;
                    let v = le32(image, at)?;
                    put32(image, at, v.wrapping_add(delta))?;
                    n += 1;
                }
                _ => return Err(Error::Reloc),
            }
        }
        o += block;
    }
    Ok(n)
}

/// One export: the address (an RVA) or the `DLL.Name` / `DLL.#ordinal` string of a forwarder.
pub enum Export<'a> {
    Rva(u32),
    Forward(&'a [u8]),
}

pub struct Exports<'a> {
    img: &'a [u8],
    lo: u32,
    hi: u32,
    ordinal_base: u32,
    pub functions: u32,
    pub names: u32,
    funcs: usize,
    name_table: usize,
    ordinal_table: usize,
}

/// The export table of a mapped image, or `None` if it has none.
pub fn exports<'a>(info: &Info, img: &'a [u8]) -> Result<Option<Exports<'a>>, Error> {
    let (rva, size) = info.export;
    if rva == 0 {
        return Ok(None);
    }
    let o = rva as usize;
    Ok(Some(Exports {
        img,
        lo: rva,
        hi: rva.wrapping_add(size),
        ordinal_base: le32(img, o + 16)?,
        functions: le32(img, o + 20)?,
        names: le32(img, o + 24)?,
        funcs: le32(img, o + 28)? as usize,
        name_table: le32(img, o + 32)? as usize,
        ordinal_table: le32(img, o + 36)? as usize,
    }))
}

impl<'a> Exports<'a> {
    fn entry(&self, index: u32) -> Result<Option<Export<'a>>, Error> {
        if index >= self.functions {
            return Ok(None);
        }
        let r = le32(self.img, self.funcs + 4 * index as usize)?;
        Ok(match r {
            0 => None,
            r if r >= self.lo && r < self.hi => Some(Export::Forward(cstr(self.img, r as usize)?)),
            r => Some(Export::Rva(r)),
        })
    }

    pub fn by_ordinal(&self, ordinal: u32) -> Result<Option<Export<'a>>, Error> {
        match ordinal.checked_sub(self.ordinal_base) {
            Some(i) => self.entry(i),
            None => Ok(None),
        }
    }

    /// A linear search: the table is sorted by the format, but nothing here relies on it.
    pub fn by_name(&self, name: &[u8]) -> Result<Option<Export<'a>>, Error> {
        for i in 0..self.names as usize {
            if cstr(self.img, le32(self.img, self.name_table + 4 * i)? as usize)? == name {
                return self.entry(le16(self.img, self.ordinal_table + 2 * i)?);
            }
        }
        Ok(None)
    }

    pub fn forwarders(&self) -> Result<u32, Error> {
        let mut n = 0;
        for i in 0..self.functions {
            n += u32::from(matches!(self.entry(i)?, Some(Export::Forward(_))));
        }
        Ok(n)
    }
}

#[derive(Clone, Copy)]
pub enum Sym<'a> {
    Name(&'a [u8]),
    Ordinal(u32),
}

/// Every import of a mapped image in table order, as `(DLL name, symbol, IAT slot RVA)`. A descriptor with no
/// import-name table (`OriginalFirstThunk` 0) is read from its own IAT, which then holds names, not addresses.
pub fn for_each_import(info: &Info, img: &[u8], mut f: impl FnMut(&[u8], Sym, usize) -> Result<(), Error>) -> Result<(), Error> {
    let mut d = info.import.0 as usize;
    if d == 0 {
        return Ok(());
    }
    while le32(img, d + 12)? != 0 {
        let dll = cstr(img, le32(img, d + 12)? as usize)?;
        let (oft, ft) = (le32(img, d)? as usize, le32(img, d + 16)? as usize);
        let mut i = 0;
        loop {
            let v = le32(img, if oft != 0 { oft } else { ft } + 4 * i)?;
            if v == 0 {
                break;
            }
            let sym = if v & 0x8000_0000 != 0 { Sym::Ordinal(v & 0xffff) } else { Sym::Name(cstr(img, v as usize + 2)?) };
            f(dll, sym, ft + 4 * i)?;
            i += 1;
        }
        d += 20;
    }
    Ok(())
}

/// Resolve every import with `resolve(DLL name, symbol)`, which gives the absolute address to store in the IAT slot, or
/// `None` to leave the slot alone.
pub fn snap(info: &Info, img: &mut [u8], mut resolve: impl FnMut(&[u8], Sym) -> Option<u32>) -> Result<(), Error> {
    let mut d = info.import.0 as usize;
    if d == 0 {
        return Ok(());
    }
    while le32(img, d + 12)? != 0 {
        let (oft, ft) = (le32(img, d)? as usize, le32(img, d + 16)? as usize);
        let mut i = 0;
        loop {
            let v = le32(img, if oft != 0 { oft } else { ft } + 4 * i)?;
            if v == 0 {
                break;
            }
            let found = {
                let ro: &[u8] = img;
                let dll = cstr(ro, le32(ro, d + 12)? as usize)?;
                let sym = if v & 0x8000_0000 != 0 { Sym::Ordinal(v & 0xffff) } else { Sym::Name(cstr(ro, v as usize + 2)?) };
                resolve(dll, sym)
            };
            if let Some(a) = found {
                put32(img, ft + 4 * i, a)?;
            }
            i += 1;
        }
        d += 20;
    }
    Ok(())
}
