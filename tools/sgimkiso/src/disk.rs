//! The target disk as arcinst leaves it (6 MB FAT12 system partition, FAT16 D: with arcinst's CHS 64/32) with the local source staged on D:.
//! The FAT writer is ours and writes only 8.3 entries: the library tried wrote long-name entries even for `.` and `..`, which NT refused.
use crate::iso::{Data, Iso};
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

pub const DISK_BYTES: u64 = 2 << 30;
const SYS_START: u64 = 32;
const SYS_SECTORS: u64 = 12256;
const D_START: u64 = 12320;
const D_SECTORS: u64 = 4181984;
const EXT_START: u64 = 12288;
const ROOT_ENTRIES: u64 = 512;
/// Where the local source goes on D:.
pub const LOCAL_SRC: &str = "$WIN_NT$.~LS";
/// The files' time stamp, the NT CD's own date, so the disk is the same every time.
const DOS_DATE: u16 = ((1996 - 1980) << 9) | (10 << 5) | 14;
const DOS_TIME: u16 = (1 << 11) | (38 << 5);

fn entry(boot: u8, chs0: [u8; 3], typ: u8, chs1: [u8; 3], start: u32, size: u32) -> [u8; 16] {
    let mut e = [0u8; 16];
    e[0] = boot;
    e[1..4].copy_from_slice(&chs0);
    e[4] = typ;
    e[5..8].copy_from_slice(&chs1);
    e[8..12].copy_from_slice(&start.to_le_bytes());
    e[12..16].copy_from_slice(&size.to_le_bytes());
    e
}

struct Geometry {
    spc: u64,
    fat_sectors: u64,
    clusters: u64,
    fat16: bool,
}

/// The cluster count and FAT size for a volume of SECTORS with SPC sectors a cluster.
fn geometry(sectors: u64, spc: u64, fat16: bool) -> Geometry {
    let root = ROOT_ENTRIES * 32 / 512;
    let mut fat_sectors = 1;
    loop {
        let clusters = (sectors - 1 - root - 2 * fat_sectors) / spc;
        let bytes = if fat16 { (clusters + 2) * 2 } else { ((clusters + 2) * 3).div_ceil(2) };
        let need = bytes.div_ceil(512);
        if need <= fat_sectors {
            return Geometry { spc, fat_sectors, clusters, fat16 };
        }
        fat_sectors = need;
    }
}

/// The boot sector of a volume: MS-DOS 5 BPB with arcinst's geometry, a jump over it and no boot code (no MIPS machine reads it).
fn boot_sector(g: &Geometry, start: u64, sectors: u64, label: &str) -> [u8; 512] {
    let mut b = [0u8; 512];
    b[..3].copy_from_slice(&[0xEB, 0x3C, 0x90]);
    b[3..11].copy_from_slice(b"MSDOS5.0");
    b[11..13].copy_from_slice(&512u16.to_le_bytes());
    b[13] = g.spc as u8;
    b[14..16].copy_from_slice(&1u16.to_le_bytes());
    b[16] = 2;
    b[17..19].copy_from_slice(&(ROOT_ENTRIES as u16).to_le_bytes());
    b[19..21].copy_from_slice(&(if sectors < 65536 { sectors as u16 } else { 0 }).to_le_bytes());
    b[21] = 0xF8;
    b[22..24].copy_from_slice(&(g.fat_sectors as u16).to_le_bytes());
    b[24..26].copy_from_slice(&32u16.to_le_bytes());
    b[26..28].copy_from_slice(&64u16.to_le_bytes());
    b[28..32].copy_from_slice(&(start as u32).to_le_bytes());
    b[32..36].copy_from_slice(&(if sectors < 65536 { 0 } else { sectors as u32 }).to_le_bytes());
    b[36] = 0x80;
    b[38] = 0x29;
    b[39..43].copy_from_slice(&0x4E54_4953u32.to_le_bytes());
    let mut l = [b' '; 11];
    l[..label.len()].copy_from_slice(label.as_bytes());
    b[43..54].copy_from_slice(&l);
    b[54..62].copy_from_slice(if g.fat16 { b"FAT16   " } else { b"FAT12   " });
    b[510..].copy_from_slice(&[0x55, 0xAA]);
    b
}

/// An 8.3 name as the 11 bytes of a directory entry, or an error when it is not an upper-case one.
fn short_name(n: &str) -> Result<[u8; 11], String> {
    let (base, ext) = n.split_once('.').unwrap_or((n, ""));
    let ok = |s: &str| s.bytes().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || b"$%'-_@~`!(){}^#&".contains(&c));
    if base.is_empty() || base.len() > 8 || ext.len() > 3 || !ok(base) || !ok(ext) {
        return Err(format!("{n} is not an upper-case 8.3 name"));
    }
    let mut out = [b' '; 11];
    out[..base.len()].copy_from_slice(base.as_bytes());
    out[8..8 + ext.len()].copy_from_slice(ext.as_bytes());
    Ok(out)
}

enum Item {
    Dir(BTreeMap<String, Item>, Vec<String>),
    File(Data),
}

struct Placed {
    first: u16,
    clusters: u64,
}

/// The tree's directories and files with the clusters each takes: directories first, then files, each contiguous.
struct Layout<'a> {
    next: u64,
    max: u64,
    placed: BTreeMap<*const Item, Placed>,
    order: Vec<&'a Item>,
}

fn size_of(i: &Item) -> u64 {
    match i {
        Item::File(Data::Mem(v)) => v.len() as u64,
        Item::File(Data::Iso { size, .. }) => *size as u64,
        Item::Dir(..) => 0,
    }
}

fn insert(root: &mut Item, path: &str, data: Data) -> Result<(), String> {
    let mut parts: Vec<&str> = path.split('/').collect();
    let name = parts.pop().unwrap();
    short_name(name).map_err(|e| format!("{path}: {e}"))?;
    let mut cur = root;
    for d in parts {
        short_name(d).map_err(|e| format!("{path}: {e}"))?;
        let Item::Dir(kids, order) = cur else { unreachable!() };
        if !kids.contains_key(d) {
            kids.insert(d.to_string(), Item::Dir(BTreeMap::new(), vec![]));
            order.push(d.to_string());
        }
        cur = kids.get_mut(d).unwrap();
        if !matches!(cur, Item::Dir(..)) {
            return Err(format!("{path}: {d} is a file"));
        }
    }
    let Item::Dir(kids, order) = cur else { unreachable!() };
    if kids.insert(name.to_string(), Item::File(data)).is_some() {
        return Err(format!("{path} is listed twice"));
    }
    order.push(name.to_string());
    Ok(())
}

impl<'a> Layout<'a> {
    fn take(&mut self, bytes: u64, cluster: u64) -> Result<Placed, String> {
        let clusters = bytes.div_ceil(cluster);
        let first = self.next;
        if clusters > 0 && first + clusters > self.max + 2 {
            return Err("the files do not fit on D:".into());
        }
        self.next += clusters;
        Ok(Placed { first: if clusters == 0 { 0 } else { first as u16 }, clusters })
    }

    fn dirs(&mut self, item: &'a Item, root: bool, cluster: u64) -> Result<(), String> {
        let Item::Dir(kids, _) = item else { return Ok(()) };
        if !root {
            let p = self.take((kids.len() as u64 + 2) * 32, cluster)?;
            self.placed.insert(item as *const Item, p);
        }
        self.order.push(item);
        for k in kids.values() {
            self.dirs(k, false, cluster)?;
        }
        Ok(())
    }

    fn files(&mut self, item: &'a Item, cluster: u64) -> Result<(), String> {
        match item {
            Item::File(_) => {
                let p = self.take(size_of(item), cluster)?;
                self.placed.insert(item as *const Item, p);
            }
            Item::Dir(kids, _) => {
                for k in kids.values() {
                    self.files(k, cluster)?;
                }
            }
        }
        Ok(())
    }
}

fn dirent(name: &[u8; 11], attr: u8, first: u16, size: u32) -> [u8; 32] {
    let mut e = [0u8; 32];
    e[..11].copy_from_slice(name);
    e[11] = attr;
    for at in [14, 22] {
        e[at..at + 2].copy_from_slice(&DOS_TIME.to_le_bytes());
        e[at + 2..at + 4].copy_from_slice(&DOS_DATE.to_le_bytes());
    }
    e[18..20].copy_from_slice(&DOS_DATE.to_le_bytes());
    e[26..28].copy_from_slice(&first.to_le_bytes());
    e[28..32].copy_from_slice(&size.to_le_bytes());
    e
}

/// Formats D: and puts FILES (path from D:'s root, data) on it; the data of source-image files is read from SRC.
fn write_d(f: &File, files: &[(String, Data)], src: &mut Iso) -> Result<(), String> {
    let io = |e: io::Error| e.to_string();
    let g = geometry(D_SECTORS, 64, true);
    let cluster = g.spc * 512;
    let mut root = Item::Dir(BTreeMap::new(), vec![]);
    for (p, d) in files {
        insert(&mut root, p, d.clone())?;
    }
    let mut lay = Layout { next: 2, max: g.clusters, placed: BTreeMap::new(), order: vec![] };
    lay.dirs(&root, true, cluster)?;
    lay.files(&root, cluster)?;
    let base = D_START * 512;
    let data_at = |c: u64| base + (1 + 2 * g.fat_sectors + ROOT_ENTRIES * 32 / 512) * 512 + (c - 2) * cluster;
    // the FAT: media byte, end mark, then each chain
    let mut fat = vec![0u16; (g.fat_sectors * 256) as usize];
    fat[0] = 0xFFF8;
    fat[1] = 0xFFFF;
    for p in lay.placed.values() {
        for i in 0..p.clusters {
            fat[(p.first as u64 + i) as usize] = if i + 1 == p.clusters { 0xFFFF } else { p.first + i as u16 + 1 };
        }
    }
    let mut w = BufWriter::with_capacity(1 << 20, f.try_clone().map_err(io)?);
    w.seek(SeekFrom::Start(base)).map_err(io)?;
    w.write_all(&boot_sector(&g, D_START, D_SECTORS, "NT")).map_err(io)?;
    let fat_bytes: Vec<u8> = fat.iter().flat_map(|v| v.to_le_bytes()).collect();
    w.write_all(&fat_bytes).map_err(io)?;
    w.write_all(&fat_bytes).map_err(io)?;
    // directories: each in its own clusters (the root in its fixed area), `.` and `..` first
    let first_of = |i: &Item| lay.placed.get(&(i as *const Item)).map(|p| p.first).unwrap_or(0);
    let mut parents: BTreeMap<*const Item, u16> = BTreeMap::new();
    for d in &lay.order {
        let Item::Dir(kids, order) = d else { continue };
        for k in kids.values() {
            parents.insert(k as *const Item, first_of(d));
        }
        let mut buf = vec![];
        if std::ptr::eq(*d, &root) {
            buf.extend(dirent(b"NT         ", 0x08, 0, 0));
        } else {
            buf.extend(dirent(b".          ", 0x10, first_of(d), 0));
            buf.extend(dirent(b"..         ", 0x10, parents[&(*d as *const Item)], 0));
        }
        for n in order {
            let k = &kids[n];
            let sz = size_of(k);
            buf.extend(dirent(&short_name(n)?, if matches!(k, Item::Dir(..)) { 0x10 } else { 0x20 }, first_of(k), sz as u32));
        }
        if std::ptr::eq(*d, &root) {
            if buf.len() as u64 > ROOT_ENTRIES * 32 {
                return Err(format!("D:'s root holds {} entries, the most is {ROOT_ENTRIES}", buf.len() / 32));
            }
            w.seek(SeekFrom::Start(base + (1 + 2 * g.fat_sectors) * 512)).map_err(io)?;
        } else {
            w.seek(SeekFrom::Start(data_at(first_of(d) as u64))).map_err(io)?;
        }
        w.write_all(&buf).map_err(io)?;
    }
    for (p, d) in files {
        let mut item = &root;
        for part in p.split('/') {
            let Item::Dir(kids, _) = item else { unreachable!() };
            item = &kids[part];
        }
        let placed = &lay.placed[&(item as *const Item)];
        if placed.clusters == 0 {
            continue;
        }
        w.seek(SeekFrom::Start(data_at(placed.first as u64))).map_err(io)?;
        match d {
            Data::Mem(v) => w.write_all(v).map_err(io)?,
            Data::Iso { lba, size } => src.copy_file(*lba, *size, &mut w).map_err(|e| format!("{p}: {e}"))?,
        }
    }
    w.flush().map_err(io)
}

/// Writes PATH: the partition tables, an empty system partition, and D: holding FILES.
pub fn write(path: &Path, files: &[(String, Data)], src: &mut Iso) -> Result<(), String> {
    let io = |e: io::Error| e.to_string();
    let mut f = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(path).map_err(io)?;
    f.set_len(DISK_BYTES).map_err(io)?;
    let mut mbr = [0u8; 512];
    mbr[446..462].copy_from_slice(&entry(0, [1, 1, 0], 6, [0x3f, 0x20, 0x05], SYS_START as u32, SYS_SECTORS as u32));
    mbr[462..478].copy_from_slice(&entry(0, [0, 1, 6], 5, [0x3f, 0xe0, 0xff], EXT_START as u32, 4182016));
    mbr[510..].copy_from_slice(&[0x55, 0xaa]);
    let mut ebr = [0u8; 512];
    ebr[446..462].copy_from_slice(&entry(0, [1, 1, 6], 6, [0x3f, 0xe0, 0xff], 32, 4181984));
    ebr[510..].copy_from_slice(&[0x55, 0xaa]);
    f.write_all(&mbr).map_err(io)?;
    f.seek(SeekFrom::Start(EXT_START * 512)).map_err(io)?;
    f.write_all(&ebr).map_err(io)?;
    let g = geometry(SYS_SECTORS, 8, false);
    f.seek(SeekFrom::Start(SYS_START * 512)).map_err(io)?;
    f.write_all(&boot_sector(&g, SYS_START, SYS_SECTORS, "SYSTEM")).map_err(io)?;
    let mut fat = vec![0u8; (g.fat_sectors * 512) as usize];
    fat[..3].copy_from_slice(&[0xF8, 0xFF, 0xFF]);
    f.write_all(&fat).map_err(io)?;
    f.write_all(&fat).map_err(io)?;
    f.seek(SeekFrom::Start((SYS_START + 1 + 2 * g.fat_sectors) * 512)).map_err(io)?;
    f.write_all(&dirent(b"SYSTEM     ", 0x08, 0, 0)).map_err(io)?;
    write_d(&f, files, src)
}

/// Every file on D: of a disk this module wrote, by upper-case path: the tests' read-back, which follows FAT chains as a file system does.
pub fn read_d(path: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let io = |e: io::Error| e.to_string();
    let mut f = File::open(path).map_err(io)?;
    let base = D_START * 512;
    let g = geometry(D_SECTORS, 64, true);
    let mut rd = |at: u64, n: usize| -> Result<Vec<u8>, String> {
        let mut b = vec![0u8; n];
        f.seek(SeekFrom::Start(at)).map_err(io)?;
        f.read_exact(&mut b).map_err(io)?;
        Ok(b)
    };
    let bs = rd(base, 512)?;
    if bs[510..] != [0x55, 0xAA] || u16::from_le_bytes([bs[22], bs[23]]) as u64 != g.fat_sectors {
        return Err("D: has no boot sector of ours".into());
    }
    let fat: Vec<u16> = rd(base + 512, (g.fat_sectors * 512) as usize)?.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let cluster = g.spc * 512;
    let root_at = base + (1 + 2 * g.fat_sectors) * 512;
    let data_at = |c: u64| root_at + ROOT_ENTRIES * 32 + (c - 2) * cluster;
    let chain = |first: u16, rd: &mut dyn FnMut(u64, usize) -> Result<Vec<u8>, String>| -> Result<Vec<u8>, String> {
        let (mut c, mut out) = (first, vec![]);
        while (2..0xFFF8).contains(&c) {
            out.extend(rd(data_at(c as u64), cluster as usize)?);
            c = fat[c as usize];
        }
        Ok(out)
    };
    fn walk(dir: &[u8], prefix: &str, out: &mut BTreeMap<String, Vec<u8>>, chain: &dyn Fn(u16, &mut dyn FnMut(u64, usize) -> Result<Vec<u8>, String>) -> Result<Vec<u8>, String>, rd: &mut dyn FnMut(u64, usize) -> Result<Vec<u8>, String>) -> Result<(), String> {
        for e in dir.chunks(32) {
            if e[0] == 0 {
                break;
            }
            if e[11] == 0x0F || e[11] & 0x08 != 0 || e[0] == b'.' {
                continue;
            }
            let (b, x) = (String::from_utf8_lossy(&e[..8]).trim_end().to_string(), String::from_utf8_lossy(&e[8..11]).trim_end().to_string());
            let name = if x.is_empty() { b } else { format!("{b}.{x}") };
            let (first, size) = (u16::from_le_bytes([e[26], e[27]]), u32::from_le_bytes(e[28..32].try_into().unwrap()) as usize);
            let data = if first == 0 { vec![] } else { chain(first, rd)? };
            if e[11] & 0x10 != 0 {
                walk(&data, &format!("{prefix}{name}/"), out, chain, rd)?;
            } else {
                out.insert(format!("{prefix}{name}"), data[..size].to_vec());
            }
        }
        Ok(())
    }
    let root = rd(root_at, (ROOT_ENTRIES * 32) as usize)?;
    let mut out = BTreeMap::new();
    walk(&root, "", &mut out, &chain, &mut rd)?;
    Ok(out)
}
