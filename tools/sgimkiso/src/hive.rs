//! Reads a `regf` registry hive as NT 4.0 writes it and adds keys to it, which is how SGI's NT 4.0 CD put its display driver's `Device0` into the `SYSTEM` template.
//! Subkey lists are written as `lf` (NT 4.0 does not read `lh`), keys and values go in one new bin at the end, and the cells they replace are freed.
use std::collections::BTreeMap;

const BASE: usize = 0x1000;
const BIN_HEAD: usize = 0x20;
const NONE: u32 = 0xffff_ffff;
/// Entries per `lf` leaf before a list becomes an `ri` of leaves.
const LEAF_MAX: usize = 400;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Val {
    Dword(u32),
    Sz(String),
    MultiSz(Vec<String>),
}

impl Val {
    fn typ(&self) -> u32 {
        match self {
            Val::Dword(_) => 4,
            Val::Sz(_) => 1,
            Val::MultiSz(_) => 7,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let utf16 = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        match self {
            Val::Dword(v) => v.to_le_bytes().to_vec(),
            Val::Sz(s) => [utf16(s), vec![0, 0]].concat(),
            Val::MultiSz(v) => v.iter().flat_map(|s| [utf16(s), vec![0, 0]].concat()).chain([0, 0]).collect(),
        }
    }
}

/// A key to add: its name, its values and its subkeys.
#[derive(Clone, Debug)]
pub struct Key {
    pub name: String,
    pub values: Vec<(String, Val)>,
    pub children: Vec<Key>,
}

impl Key {
    pub fn new(name: &str, values: Vec<(&str, Val)>, children: Vec<Key>) -> Key {
        Key { name: name.into(), values: values.into_iter().map(|(n, v)| (n.into(), v)).collect(), children }
    }
}

/// Every key as its lower-case path, with its values by lower-case name as (name, type, data).
pub type Dump = BTreeMap<String, BTreeMap<String, (String, u32, Vec<u8>)>>;

pub struct Hive {
    b: Vec<u8>,
}

fn u32at(b: &[u8], at: usize) -> Result<u32, String> {
    Ok(u32::from_le_bytes(b.get(at..at + 4).ok_or("a read past the end of the hive")?.try_into().unwrap()))
}

fn u16at(b: &[u8], at: usize) -> Result<usize, String> {
    Ok(u16::from_le_bytes(b.get(at..at + 2).ok_or("a read past the end of the hive")?.try_into().unwrap()) as usize)
}

fn checksum(head: &[u8]) -> u32 {
    (0..127).fold(0, |x, i| x ^ u32::from_le_bytes(head[i * 4..i * 4 + 4].try_into().unwrap()))
}

fn up8(n: usize) -> usize {
    (n + 7) & !7
}

/// The first four characters of a key name, as an `lf` entry's hint.
fn hint(name: &str) -> [u8; 4] {
    let mut h = [0u8; 4];
    for (i, c) in name.bytes().take(4).enumerate() {
        h[i] = c;
    }
    h
}

impl Hive {
    pub fn open(bytes: Vec<u8>) -> Result<Hive, String> {
        if bytes.len() < BASE || &bytes[..4] != b"regf" {
            return Err("not a registry hive (no regf)".into());
        }
        if checksum(&bytes) != u32at(&bytes, 0x1fc)? {
            return Err("the header's checksum is wrong".into());
        }
        let len = u32at(&bytes, 0x28)? as usize;
        if bytes.len() != BASE + len {
            return Err(format!("the header says {len} bytes of bins and the file holds {}", bytes.len() - BASE));
        }
        let mut at = 0;
        while at < len {
            if bytes.get(BASE + at..BASE + at + 4) != Some(b"hbin") || u32at(&bytes, BASE + at + 4)? as usize != at {
                return Err(format!("no bin at {at:#x}"));
            }
            let size = u32at(&bytes, BASE + at + 8)? as usize;
            if size == 0 || size % 0x1000 != 0 {
                return Err(format!("the bin at {at:#x} is {size:#x} bytes"));
            }
            at += size;
        }
        if at != len {
            return Err("the bins do not end with the hive".into());
        }
        let h = Hive { b: bytes };
        h.nk(u32at(&h.b, 0x24)?)?;
        Ok(h)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.b
    }

    /// An allocated cell's data (after its size field).
    fn cell(&self, off: u32) -> Result<&[u8], String> {
        let at = BASE + off as usize;
        let size = u32at(&self.b, at)? as i32;
        if size >= 0 || size as i64 % 8 != 0 {
            return Err(format!("the cell at {off:#x} is not allocated"));
        }
        self.b.get(at + 4..at + (-(size as i64)) as usize).ok_or_else(|| format!("the cell at {off:#x} runs past the hive"))
    }

    fn nk(&self, off: u32) -> Result<&[u8], String> {
        let c = self.cell(off)?;
        if c.get(..2) != Some(b"nk") || c.len() < 0x4c {
            return Err(format!("the cell at {off:#x} is not a key"));
        }
        Ok(c)
    }

    fn name_of(&self, nk: &[u8]) -> Result<String, String> {
        let raw = nk.get(0x4c..0x4c + u16at(nk, 0x48)?).ok_or("a key name runs past its cell")?;
        Ok(if u16at(nk, 2)? & 0x20 != 0 { raw.iter().map(|&c| c as char).collect() } else { String::from_utf16_lossy(&raw.chunks(2).map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect::<Vec<_>>()) })
    }

    pub fn root(&self) -> u32 {
        u32at(&self.b, 0x24).unwrap()
    }

    /// The leaf cells of a subkey list and the key offsets in them.
    fn list(&self, off: u32) -> Result<(Vec<u32>, Vec<u32>), String> {
        if off == NONE {
            return Ok((vec![], vec![]));
        }
        let c = self.cell(off)?;
        let n = u16at(c, 2)?;
        match c.get(..2) {
            Some(b"lf") | Some(b"lh") => Ok((vec![off], (0..n).map(|i| u32at(c, 4 + i * 8)).collect::<Result<_, _>>()?)),
            Some(b"li") => Ok((vec![off], (0..n).map(|i| u32at(c, 4 + i * 4)).collect::<Result<_, _>>()?)),
            Some(b"ri") => {
                let (mut cells, mut keys) = (vec![off], vec![]);
                for i in 0..n {
                    let (c2, k2) = self.list(u32at(c, 4 + i * 4)?)?;
                    cells.extend(c2);
                    keys.extend(k2);
                }
                Ok((cells, keys))
            }
            _ => Err(format!("the subkey list at {off:#x} is not lf, lh, li or ri")),
        }
    }

    fn subkeys(&self, nk: u32) -> Result<Vec<(String, u32)>, String> {
        let c = self.nk(nk)?;
        let (_, keys) = self.list(u32at(c, 0x1c)?)?;
        keys.into_iter().map(|k| Ok((self.name_of(self.nk(k)?)?, k))).collect()
    }

    /// The key at PATH (backslash separated, names compared without case), or None.
    pub fn find(&self, path: &str) -> Result<Option<u32>, String> {
        let mut cur = self.root();
        for part in path.split('\\').filter(|p| !p.is_empty()) {
            match self.subkeys(cur)?.into_iter().find(|(n, _)| n.eq_ignore_ascii_case(part)) {
                Some((_, k)) => cur = k,
                None => return Ok(None),
            }
        }
        Ok(Some(cur))
    }

    fn values_of(&self, nk: u32) -> Result<Vec<(String, u32, Vec<u8>)>, String> {
        let c = self.nk(nk)?;
        let (n, list) = (u32at(c, 0x24)? as usize, u32at(c, 0x28)?);
        if n == 0 {
            return Ok(vec![]);
        }
        let l = self.cell(list)?;
        (0..n)
            .map(|i| {
                let v = self.cell(u32at(l, i * 4)?)?;
                if v.get(..2) != Some(b"vk") {
                    return Err("a value list entry is not a value".to_string());
                }
                let raw = v.get(0x14..0x14 + u16at(v, 2)?).ok_or("a value name runs past its cell")?;
                let name: String = if u16at(v, 0x10)? & 1 != 0 { raw.iter().map(|&c| c as char).collect() } else { String::from_utf16_lossy(&raw.chunks(2).map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect::<Vec<_>>()) };
                let dl = u32at(v, 4)?;
                let (len, inline) = ((dl & 0x7fff_ffff) as usize, dl & 0x8000_0000 != 0);
                let data = if len == 0 {
                    vec![]
                } else if inline {
                    v.get(8..8 + len.min(4)).ok_or("inline data")?.to_vec()
                } else {
                    self.cell(u32at(v, 8)?)?.get(..len).ok_or("a value's data runs past its cell")?.to_vec()
                };
                Ok((name, u32at(v, 0xc)?, data))
            })
            .collect()
    }

    /// Every key and value, for comparing one hive with another.
    pub fn dump(&self) -> Result<Dump, String> {
        fn walk(h: &Hive, nk: u32, path: &str, out: &mut Dump, depth: usize) -> Result<(), String> {
            if depth > 64 {
                return Err("the key tree is deeper than 64".into());
            }
            let vals = h.values_of(nk)?.into_iter().map(|(n, t, d)| (n.to_lowercase(), (n, t, d))).collect();
            out.insert(path.to_string(), vals);
            for (name, k) in h.subkeys(nk)? {
                walk(h, k, &format!("{path}\\{}", name.to_lowercase()), out, depth + 1)?;
            }
            Ok(())
        }
        let mut out = BTreeMap::new();
        walk(self, self.root(), "", &mut out, 0)?;
        Ok(out)
    }

    /// Problems with the structure: every key's parent, subkey count and subkey order, every value's data, and each security descriptor's reference count against the keys that use it.
    pub fn check(&self) -> Vec<String> {
        let mut bad = vec![];
        let mut refs: BTreeMap<u32, u32> = BTreeMap::new();
        let mut stack = vec![(self.root(), NONE, String::new())];
        let mut seen = 0;
        while let Some((k, parent, path)) = stack.pop() {
            seen += 1;
            if seen > 1_000_000 {
                bad.push("more than a million keys: a loop".into());
                break;
            }
            let r = (|| -> Result<(), String> {
                let c = self.nk(k)?;
                let (p, nsub, sk) = (u32at(c, 0x10)?, u32at(c, 0x14)? as usize, u32at(c, 0x2c)?);
                if parent != NONE && p != parent {
                    bad.push(format!("{path}: its parent field is {p:#x}, not {parent:#x}"));
                }
                *refs.entry(sk).or_default() += 1;
                let subs = self.subkeys(k)?;
                if subs.len() != nsub {
                    bad.push(format!("{path}: it counts {nsub} subkeys and lists {}", subs.len()));
                }
                let names: Vec<String> = subs.iter().map(|s| s.0.to_uppercase()).collect();
                if names.windows(2).any(|w| w[0] >= w[1]) {
                    bad.push(format!("{path}: its subkey list is not in order"));
                }
                let maxname = subs.iter().map(|s| s.0.len() * 2).max().unwrap_or(0) as u32;
                if u32at(c, 0x34)? < maxname {
                    bad.push(format!("{path}: its longest subkey name is {maxname} bytes and it records {}", u32at(c, 0x34)?));
                }
                for v in self.values_of(k)? {
                    if u32at(c, 0x3c)? < v.0.len() as u32 * 2 || u32at(c, 0x40)? < v.2.len() as u32 {
                        bad.push(format!("{path}: value {} is longer than the key records", v.0));
                    }
                }
                for (n, s) in subs {
                    stack.push((s, k, format!("{path}\\{n}")));
                }
                Ok(())
            })();
            if let Err(e) = r {
                bad.push(format!("{path}: {e}"));
            }
        }
        for (sk, n) in refs {
            match self.cell(sk).and_then(|c| u32at(c, 0xc)) {
                Ok(have) if have == n => {}
                Ok(have) => bad.push(format!("the security descriptor at {sk:#x} counts {have} users and {n} keys use it")),
                Err(e) => bad.push(format!("the security descriptor at {sk:#x}: {e}")),
            }
        }
        bad
    }

    /// Adds KEYS (and their subkeys) under the key at PARENT in one new bin. Errors when the parent is missing or a name is already there.
    pub fn add_keys(&mut self, parent: &str, keys: &[Key]) -> Result<(), String> {
        let pk = self.find(parent)?.ok_or(format!("the hive has no key {parent}"))?;
        let existing = self.subkeys(pk)?;
        for k in keys {
            if existing.iter().any(|(n, _)| n.eq_ignore_ascii_case(&k.name)) {
                return Err(format!("{parent}\\{} is already in the hive", k.name));
            }
            if keys.iter().filter(|o| o.name.eq_ignore_ascii_case(&k.name)).count() > 1 {
                return Err(format!("{} is added twice", k.name));
            }
        }
        let hive_len = u32at(&self.b, 0x28)? as usize;
        let mut bin = Bin { start: hive_len, cells: vec![] };
        let sk = u32at(self.nk(pk)?, 0x2c)?;
        let mut added = vec![];
        let mut users = 0;
        for k in keys {
            added.push((k.name.clone(), bin.key(k, pk, sk, &mut users)?));
        }
        // the parent's list: old entries and new ones, sorted, in fresh leaves; the old leaves are freed
        let pc = self.nk(pk)?.to_vec();
        let (old_cells, old_keys) = self.list(u32at(&pc, 0x1c)?)?;
        let mut all: Vec<(String, u32)> = existing.iter().map(|(n, _)| n.clone()).zip(old_keys).collect();
        all.extend(added);
        all.sort_by_key(|(n, _)| n.to_uppercase());
        let list = bin.list(&all);
        let maxname = all.iter().map(|(n, _)| n.len() as u32 * 2).max().unwrap_or(0);
        for c in old_cells {
            let at = BASE + c as usize;
            let s = u32at(&self.b, at)? as i32;
            self.b[at..at + 4].copy_from_slice(&(-s).to_le_bytes());
        }
        let at = BASE + pk as usize + 4;
        self.b[at + 0x14..at + 0x18].copy_from_slice(&(all.len() as u32).to_le_bytes());
        self.b[at + 0x1c..at + 0x20].copy_from_slice(&list.to_le_bytes());
        let old_max = u32at(&self.b, at + 0x34)?;
        self.b[at + 0x34..at + 0x38].copy_from_slice(&old_max.max(maxname).to_le_bytes());
        let rc = BASE + sk as usize + 4 + 0xc;
        let refs = u32at(&self.b, rc)? + users;
        self.b[rc..rc + 4].copy_from_slice(&refs.to_le_bytes());
        // the bin, with what is left of its last page one free cell
        let size = (BIN_HEAD + bin.cells.len()).div_ceil(0x1000) * 0x1000;
        let mut data = Vec::with_capacity(size);
        data.extend_from_slice(b"hbin");
        data.extend_from_slice(&(hive_len as u32).to_le_bytes());
        data.extend_from_slice(&(size as u32).to_le_bytes());
        data.extend_from_slice(&[0; 16]);
        data.extend_from_slice(&(size as u32).to_le_bytes());
        data.extend_from_slice(&bin.cells);
        let rest = size - data.len();
        if rest > 0 {
            data.extend_from_slice(&(rest as u32).to_le_bytes());
            data.resize(size, 0);
        }
        self.b.extend_from_slice(&data);
        self.b[0x28..0x2c].copy_from_slice(&((hive_len + size) as u32).to_le_bytes());
        let sum = checksum(&self.b);
        self.b[0x1fc..0x200].copy_from_slice(&sum.to_le_bytes());
        Ok(())
    }
}

/// The cells of the bin being written; offsets are the hive's.
struct Bin {
    start: usize,
    cells: Vec<u8>,
}

impl Bin {
    /// Appends a cell holding DATA and returns its offset.
    fn cell(&mut self, data: &[u8]) -> u32 {
        let off = self.start + BIN_HEAD + self.cells.len();
        let size = up8(4 + data.len());
        self.cells.extend_from_slice(&(-(size as i32)).to_le_bytes());
        self.cells.extend_from_slice(data);
        self.cells.resize(self.cells.len() + size - 4 - data.len(), 0);
        off as u32
    }

    fn key(&mut self, k: &Key, parent: u32, sk: u32, users: &mut u32) -> Result<u32, String> {
        if !k.name.is_ascii() || k.name.is_empty() || k.name.contains('\\') {
            return Err(format!("key name {:?} is not plain ASCII", k.name));
        }
        *users += 1;
        let mut vals = vec![];
        let (mut maxv, mut maxd) = (0u32, 0u32);
        for (name, v) in &k.values {
            let data = v.bytes();
            maxv = maxv.max(name.len() as u32 * 2);
            maxd = maxd.max(data.len() as u32);
            let mut vk = [b"vk".to_vec(), (name.len() as u16).to_le_bytes().to_vec()].concat();
            if data.len() <= 4 {
                vk.extend_from_slice(&(0x8000_0000 | data.len() as u32).to_le_bytes());
                let mut inline = data.clone();
                inline.resize(4, 0);
                vk.extend_from_slice(&inline);
            } else {
                vk.extend_from_slice(&(data.len() as u32).to_le_bytes());
                vk.extend_from_slice(&self.cell(&data).to_le_bytes());
            }
            vk.extend_from_slice(&v.typ().to_le_bytes());
            vk.extend_from_slice(&[1, 0, 0, 0]);
            vk.extend_from_slice(name.as_bytes());
            vals.push(self.cell(&vk));
        }
        let vlist = if vals.is_empty() { NONE } else { self.cell(&vals.iter().flat_map(|o| o.to_le_bytes()).collect::<Vec<u8>>()) };
        // the key's own cell comes first so its children can name it as their parent; its fields are filled in below
        let nk_at = self.cells.len();
        let me = self.cell(&vec![0u8; 0x4c + k.name.len()]);
        let mut ids = vec![];
        for c in &k.children {
            ids.push((c.name.clone(), self.key(c, me, sk, users)?));
        }
        ids.sort_by_key(|(n, _)| n.to_uppercase());
        let list = if ids.is_empty() { NONE } else { self.list(&ids) };
        let maxsub = ids.iter().map(|(n, _)| n.len() as u32 * 2).max().unwrap_or(0);
        let mut nk = vec![0u8; 0x4c];
        nk[..2].copy_from_slice(b"nk");
        nk[2..4].copy_from_slice(&0x20u16.to_le_bytes());
        nk[0x10..0x14].copy_from_slice(&parent.to_le_bytes());
        nk[0x14..0x18].copy_from_slice(&(ids.len() as u32).to_le_bytes());
        nk[0x18..0x1c].copy_from_slice(&NONE.to_le_bytes());
        nk[0x1c..0x20].copy_from_slice(&list.to_le_bytes());
        nk[0x20..0x24].copy_from_slice(&NONE.to_le_bytes());
        nk[0x24..0x28].copy_from_slice(&(vals.len() as u32).to_le_bytes());
        nk[0x28..0x2c].copy_from_slice(&vlist.to_le_bytes());
        nk[0x2c..0x30].copy_from_slice(&sk.to_le_bytes());
        nk[0x30..0x34].copy_from_slice(&NONE.to_le_bytes());
        nk[0x34..0x38].copy_from_slice(&maxsub.to_le_bytes());
        nk[0x3c..0x40].copy_from_slice(&maxv.to_le_bytes());
        nk[0x40..0x44].copy_from_slice(&maxd.to_le_bytes());
        nk[0x48..0x4a].copy_from_slice(&(k.name.len() as u16).to_le_bytes());
        nk.extend_from_slice(k.name.as_bytes());
        self.cells[nk_at + 4..nk_at + 4 + nk.len()].copy_from_slice(&nk);
        Ok(me)
    }

    /// An `lf` leaf for ENTRIES (sorted), or an `ri` over several; returns the list's offset.
    fn list(&mut self, entries: &[(String, u32)]) -> u32 {
        let leaves: Vec<u32> = entries
            .chunks(LEAF_MAX)
            .map(|ch| {
                let mut d = [b"lf".to_vec(), (ch.len() as u16).to_le_bytes().to_vec()].concat();
                for (n, o) in ch {
                    d.extend_from_slice(&o.to_le_bytes());
                    d.extend_from_slice(&hint(n));
                }
                self.cell(&d)
            })
            .collect();
        if leaves.len() == 1 {
            return leaves[0];
        }
        let mut d = [b"ri".to_vec(), (leaves.len() as u16).to_le_bytes().to_vec()].concat();
        for l in leaves {
            d.extend_from_slice(&l.to_le_bytes());
        }
        self.cell(&d)
    }
}

/// An empty hive with only a root key and a placeholder security descriptor, to build test hives from.
pub fn empty(root: &str) -> Hive {
    let mut bin = Bin { start: 0, cells: vec![] };
    let sk = bin.cell(&[b"sk".to_vec(), vec![0; 2], 0x20u32.to_le_bytes().to_vec(), 0x20u32.to_le_bytes().to_vec(), 1u32.to_le_bytes().to_vec(), 4u32.to_le_bytes().to_vec(), vec![1, 0, 0, 0]].concat());
    let mut users = 0;
    let mut k = Key::new(root, vec![], vec![]);
    k.name = root.into();
    let r = bin.key(&k, NONE, sk, &mut users).unwrap();
    // the root is a hive entry that cannot be deleted
    let at = r as usize - BIN_HEAD + 4;
    bin.cells[at + 2..at + 4].copy_from_slice(&0x2cu16.to_le_bytes());
    let sk_ref = sk as usize - BIN_HEAD + 4 + 0xc;
    bin.cells[sk_ref..sk_ref + 4].copy_from_slice(&users.to_le_bytes());
    let size = (BIN_HEAD + bin.cells.len()).div_ceil(0x1000) * 0x1000;
    let mut b = vec![0u8; BASE];
    b[..4].copy_from_slice(b"regf");
    b[4..8].copy_from_slice(&1u32.to_le_bytes());
    b[8..12].copy_from_slice(&1u32.to_le_bytes());
    b[0x14..0x18].copy_from_slice(&1u32.to_le_bytes());
    b[0x18..0x1c].copy_from_slice(&3u32.to_le_bytes());
    b[0x20..0x24].copy_from_slice(&1u32.to_le_bytes());
    b[0x24..0x28].copy_from_slice(&r.to_le_bytes());
    b[0x28..0x2c].copy_from_slice(&(size as u32).to_le_bytes());
    b[0x2c..0x30].copy_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(b"hbin");
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&(size as u32).to_le_bytes());
    b.extend_from_slice(&[0; 16]);
    b.extend_from_slice(&(size as u32).to_le_bytes());
    b.extend_from_slice(&bin.cells);
    let rest = size - (BIN_HEAD + bin.cells.len());
    b.extend_from_slice(&(rest as u32).to_le_bytes());
    b.resize(BASE + size, 0);
    let sum = checksum(&b);
    b[0x1fc..0x200].copy_from_slice(&sum.to_le_bytes());
    Hive { b }
}
