//! Zero-dependency ELF32/ELF64 reader (BE and LE) for sections and symbols.

#[derive(Clone, Debug)]
pub struct Section {
    pub name: String,
    pub addr: u64,
    pub offset: u64,
    pub size: u64,
    pub flags: u64,
}

#[derive(Clone, Debug)]
pub struct Symbol {
    pub name: String,
    pub addr: u64,
    pub size: u64,
    pub section_index: u16,
}

#[derive(Clone, Debug)]
pub struct ElfInfo {
    pub is_64: bool,
    pub big_endian: bool,
    pub entry: u64,
    pub sections: Vec<Section>,
    pub symbols: Vec<Symbol>,
}

fn r16(b: &[u8], off: usize, be: bool) -> u16 {
    let a = [b[off], b[off + 1]];
    if be { u16::from_be_bytes(a) } else { u16::from_le_bytes(a) }
}

fn r32(b: &[u8], off: usize, be: bool) -> u32 {
    let a = [b[off], b[off + 1], b[off + 2], b[off + 3]];
    if be { u32::from_be_bytes(a) } else { u32::from_le_bytes(a) }
}

fn r64(b: &[u8], off: usize, be: bool) -> u64 {
    let a = [
        b[off], b[off + 1], b[off + 2], b[off + 3], b[off + 4], b[off + 5], b[off + 6], b[off + 7],
    ];
    if be { u64::from_be_bytes(a) } else { u64::from_le_bytes(a) }
}

fn cstr(tab: &[u8], off: usize) -> String {
    if off >= tab.len() {
        return String::new();
    }
    let end = tab[off..].iter().position(|&c| c == 0).map_or(tab.len(), |n| off + n);
    String::from_utf8_lossy(&tab[off..end]).into_owned()
}

pub fn parse(bytes: &[u8]) -> Result<ElfInfo, String> {
    if bytes.len() < 52 || &bytes[0..4] != b"\x7fELF" {
        return Err("not an ELF file".into());
    }
    let is_64 = match bytes[4] {
        1 => false,
        2 => true,
        c => return Err(format!("unknown ELF class {c}")),
    };
    let be = match bytes[5] {
        1 => false,
        2 => true,
        d => return Err(format!("unknown ELF endian {d}")),
    };
    let (entry, shoff, shentsize, shnum, shstrndx) = if is_64 {
        if bytes.len() < 64 {
            return Err("truncated ELF64 header".into());
        }
        (
            r64(bytes, 24, be),
            r64(bytes, 40, be) as usize,
            r16(bytes, 58, be) as usize,
            r16(bytes, 60, be) as usize,
            r16(bytes, 62, be) as usize,
        )
    } else {
        (
            u64::from(r32(bytes, 24, be)),
            r32(bytes, 32, be) as usize,
            r16(bytes, 46, be) as usize,
            r16(bytes, 48, be) as usize,
            r16(bytes, 50, be) as usize,
        )
    };

    let mut raw_sh = Vec::with_capacity(shnum);
    for i in 0..shnum {
        let base = shoff + i * shentsize;
        if base + shentsize > bytes.len() {
            return Err("section header out of bounds".into());
        }
        let (sh_name, sh_type, sh_flags, sh_addr, sh_offset, sh_size, sh_link, sh_entsize) = if is_64 {
            (
                r32(bytes, base, be) as usize,
                r32(bytes, base + 4, be),
                r64(bytes, base + 8, be),
                r64(bytes, base + 16, be),
                r64(bytes, base + 24, be),
                r64(bytes, base + 32, be),
                r32(bytes, base + 40, be) as usize,
                r64(bytes, base + 56, be) as usize,
            )
        } else {
            (
                r32(bytes, base, be) as usize,
                r32(bytes, base + 4, be),
                u64::from(r32(bytes, base + 8, be)),
                u64::from(r32(bytes, base + 12, be)),
                u64::from(r32(bytes, base + 16, be)),
                u64::from(r32(bytes, base + 20, be)),
                r32(bytes, base + 24, be) as usize,
                r32(bytes, base + 36, be) as usize,
            )
        };
        raw_sh.push((sh_name, sh_type, sh_flags, sh_addr, sh_offset, sh_size, sh_link, sh_entsize));
    }

    let shstr = raw_sh
        .get(shstrndx)
        .and_then(|s| bytes.get(s.4 as usize..(s.4 + s.5) as usize))
        .unwrap_or(&[]);

    let sections: Vec<Section> = raw_sh
        .iter()
        .map(|s| Section {
            name: cstr(shstr, s.0),
            addr: s.3,
            offset: s.4,
            size: s.5,
            flags: s.2,
        })
        .collect();

    let mut symbols = Vec::new();
    for s in &raw_sh {
        if s.1 != 2 || s.7 == 0 {
            continue; // SHT_SYMTAB
        }
        let strtab = raw_sh
            .get(s.6)
            .and_then(|st| bytes.get(st.4 as usize..(st.4 + st.5) as usize))
            .unwrap_or(&[]);
        let count = (s.5 as usize) / s.7;
        for i in 0..count {
            let off = s.4 as usize + i * s.7;
            if off + s.7 > bytes.len() {
                break;
            }
            let (st_name, st_shndx, st_value, st_size) = if is_64 {
                (
                    r32(bytes, off, be) as usize,
                    r16(bytes, off + 6, be),
                    r64(bytes, off + 8, be),
                    r64(bytes, off + 16, be),
                )
            } else {
                (
                    r32(bytes, off, be) as usize,
                    r16(bytes, off + 14, be),
                    u64::from(r32(bytes, off + 4, be)),
                    u64::from(r32(bytes, off + 8, be)),
                )
            };
            let name = cstr(strtab, st_name);
            if !name.is_empty() && st_size > 0 {
                symbols.push(Symbol { name, addr: st_value, size: st_size, section_index: st_shndx });
            }
        }
    }

    Ok(ElfInfo { is_64, big_endian: be, entry, sections, symbols })
}
