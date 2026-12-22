//! ISO 9660 reader and writer for the NT CD: one primary volume, identifiers copied as the source has them (no Joliet, no Rock Ridge, no El Torito).
//! The reader walks directories, as devarc's does; the writer lays the tree out again with fresh path tables and streams file data from the source image.
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

pub const SECTOR: u64 = 2048;

#[derive(Clone, Debug)]
pub enum Data {
    /// A file of the source image.
    Iso { lba: u32, size: u32 },
    Mem(Vec<u8>),
}

#[derive(Clone, Debug)]
pub struct Node {
    /// Identifier as stored (version suffix kept).
    pub name: String,
    pub date: [u8; 7],
    pub kind: Kind,
}

#[derive(Clone, Debug)]
pub enum Kind {
    Dir(Vec<Node>),
    File(Data),
}

impl Node {
    pub fn is_dir(&self) -> bool {
        matches!(self.kind, Kind::Dir(_))
    }
    pub fn size(&self) -> u64 {
        match &self.kind {
            Kind::File(Data::Iso { size, .. }) => *size as u64,
            Kind::File(Data::Mem(v)) => v.len() as u64,
            Kind::Dir(_) => 0,
        }
    }
}

/// The name without its `;version`, upper case: how paths are compared.
pub fn key(name: &str) -> String {
    name.split(';').next().unwrap_or("").trim_end_matches('.').to_uppercase()
}

pub struct Iso {
    f: File,
    pub pvd: [u8; 2048],
    pub root: Node,
    pub blocks: u32,
}

fn bad(m: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.into())
}

fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes(b[..4].try_into().unwrap())
}

impl Iso {
    pub fn open(path: &Path) -> io::Result<Iso> {
        let mut f = File::open(path)?;
        let mut pvd = [0u8; 2048];
        f.seek(SeekFrom::Start(16 * SECTOR))?;
        f.read_exact(&mut pvd).map_err(|_| bad("too short to be an ISO 9660 image"))?;
        if pvd[0] != 1 || &pvd[1..6] != b"CD001" {
            return Err(bad("no ISO 9660 primary volume descriptor at sector 16"));
        }
        if u16::from_le_bytes([pvd[128], pvd[129]]) as u64 != SECTOR {
            return Err(bad("the logical block size is not 2048"));
        }
        let blocks = le32(&pvd[80..]);
        let mut iso = Iso { f, pvd, root: Node { name: String::new(), date: [0; 7], kind: Kind::Dir(vec![]) }, blocks };
        let rec = &pvd[156..190];
        let (lba, size) = (le32(&rec[2..]), le32(&rec[10..]));
        let mut date = [0u8; 7];
        date.copy_from_slice(&rec[18..25]);
        let kids = iso.read_dir(lba, size, 0)?;
        iso.root = Node { name: String::new(), date, kind: Kind::Dir(kids) };
        Ok(iso)
    }

    fn read_dir(&mut self, lba: u32, size: u32, depth: u32) -> io::Result<Vec<Node>> {
        if depth > 32 || size > 1 << 26 {
            return Err(bad("directories nest too deep or are too large"));
        }
        let mut buf = vec![0u8; size as usize];
        self.f.seek(SeekFrom::Start(lba as u64 * SECTOR))?;
        self.f.read_exact(&mut buf).map_err(|_| bad("a directory runs past the end of the image"))?;
        let mut out = vec![];
        let mut at = 0usize;
        while at < buf.len() {
            let len = buf[at] as usize;
            if len == 0 {
                at = (at / SECTOR as usize + 1) * SECTOR as usize;
                continue;
            }
            if at + len > buf.len() || len < 34 {
                return Err(bad("a directory record is cut short"));
            }
            let r = &buf[at..at + len];
            let nl = r[32] as usize;
            if 33 + nl > len {
                return Err(bad("a directory record's name is cut short"));
            }
            let id = &r[33..33 + nl];
            if !(nl == 1 && (id[0] == 0 || id[0] == 1)) {
                let name: String = id.iter().map(|&c| c as char).collect();
                let (elba, esize) = (le32(&r[2..]), le32(&r[10..]));
                let mut date = [0u8; 7];
                date.copy_from_slice(&r[18..25]);
                let kind = if r[25] & 2 != 0 { Kind::Dir(self.read_dir(elba, esize, depth + 1)?) } else { Kind::File(Data::Iso { lba: elba, size: esize }) };
                out.push(Node { name, date, kind });
            }
            at += len;
        }
        Ok(out)
    }

    /// Streams a source file's bytes to W.
    pub fn copy_file(&mut self, lba: u32, size: u32, w: &mut dyn Write) -> io::Result<()> {
        self.f.seek(SeekFrom::Start(lba as u64 * SECTOR))?;
        let mut left = size as usize;
        let mut buf = vec![0u8; left.min(1 << 20)];
        while left > 0 {
            let n = left.min(buf.len());
            self.f.read_exact(&mut buf[..n]).map_err(|_| bad("a file runs past the end of the image"))?;
            w.write_all(&buf[..n])?;
            left -= n;
        }
        Ok(())
    }

    pub fn read_file(&mut self, lba: u32, size: u32) -> io::Result<Vec<u8>> {
        let mut v = Vec::with_capacity(size as usize);
        self.copy_file(lba, size, &mut v)?;
        Ok(v)
    }
}

impl Node {
    /// The child called NAME (compared without version suffix, in upper case).
    pub fn child(&self, name: &str) -> Option<&Node> {
        match &self.kind {
            Kind::Dir(k) => k.iter().find(|n| key(&n.name) == name.to_uppercase()),
            _ => None,
        }
    }

    pub fn find(&self, path: &str) -> Option<&Node> {
        path.split('/').filter(|p| !p.is_empty()).try_fold(self, |n, p| n.child(p))
    }

    /// Every file under this node as (UPPER/PATH, data), directories first-come order.
    pub fn files(&self) -> Vec<(String, Data)> {
        fn walk(n: &Node, prefix: &str, out: &mut Vec<(String, Data)>) {
            if let Kind::Dir(k) = &n.kind {
                for c in k {
                    let p = format!("{prefix}{}", key(&c.name));
                    match &c.kind {
                        Kind::Dir(_) => walk(c, &format!("{p}/"), out),
                        Kind::File(d) => out.push((p, d.clone())),
                    }
                }
            }
        }
        let mut out = vec![];
        walk(self, "", &mut out);
        out
    }

    /// Inserts a file at PATH (slash separated), making directories as needed. Errors when the path is taken or a parent is a file.
    pub fn insert(&mut self, path: &str, data: Vec<u8>) -> Result<(), String> {
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let (name, dirs) = parts.split_last().ok_or("empty path")?;
        let date = self.date;
        let mut cur = self;
        for d in dirs {
            let Kind::Dir(kids) = &mut cur.kind else { return Err(format!("{path}: a parent is a file")) };
            let at = match kids.iter().position(|n| key(&n.name) == d.to_uppercase()) {
                Some(i) => i,
                None => {
                    kids.push(Node { name: d.to_string(), date, kind: Kind::Dir(vec![]) });
                    kids.len() - 1
                }
            };
            cur = &mut kids[at];
            if !cur.is_dir() {
                return Err(format!("{path}: {d} is a file"));
            }
        }
        let Kind::Dir(kids) = &mut cur.kind else { return Err(format!("{path}: a parent is a file")) };
        if kids.iter().any(|n| key(&n.name) == name.to_uppercase()) {
            return Err(format!("{path} is already on the CD"));
        }
        kids.push(Node { name: name.to_string(), date, kind: Kind::File(Data::Mem(data)) });
        Ok(())
    }

    /// Removes the file at PATH.
    pub fn remove(&mut self, path: &str) -> Result<(), String> {
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
        let mut cur = self;
        for p in dir.split('/').filter(|p| !p.is_empty()) {
            let Kind::Dir(kids) = &mut cur.kind else { return Err(format!("{path}: not found")) };
            cur = kids.iter_mut().find(|n| key(&n.name) == p.to_uppercase()).ok_or(format!("{path}: not found"))?;
        }
        let Kind::Dir(kids) = &mut cur.kind else { return Err(format!("{path}: not found")) };
        let at = kids.iter().position(|n| key(&n.name) == name.to_uppercase() && !n.is_dir()).ok_or(format!("{path}: not found"))?;
        kids.remove(at);
        Ok(())
    }

    /// Replaces the data of the file at PATH.
    pub fn replace(&mut self, path: &str, data: Vec<u8>) -> Result<(), String> {
        let mut cur = self;
        for p in path.split('/').filter(|p| !p.is_empty()) {
            let Kind::Dir(kids) = &mut cur.kind else { return Err(format!("{path}: not found")) };
            cur = kids.iter_mut().find(|n| key(&n.name) == p.to_uppercase()).ok_or(format!("{path}: not found"))?;
        }
        match &mut cur.kind {
            Kind::File(d) => *d = Data::Mem(data),
            _ => return Err(format!("{path} is a directory")),
        }
        Ok(())
    }
}

/// ISO 9660 order of two identifiers: the name part and then the extension, each padded with spaces, then the version, highest first.
fn order(a: &str, b: &str) -> std::cmp::Ordering {
    fn parts(s: &str) -> (&str, &str, u32) {
        let (rest, ver) = s.split_once(';').map(|(r, v)| (r, v.parse().unwrap_or(0))).unwrap_or((s, 0));
        let (n, e) = rest.split_once('.').unwrap_or((rest, ""));
        (n, e, ver)
    }
    fn padded(a: &str, b: &str) -> std::cmp::Ordering {
        let w = a.len().max(b.len());
        format!("{a:<w$}").cmp(&format!("{b:<w$}"))
    }
    let (an, ae, av) = parts(a);
    let (bn, be, bv) = parts(b);
    padded(an, bn).then(padded(ae, be)).then(bv.cmp(&av))
}

fn both32(v: u32) -> [u8; 8] {
    let mut o = [0u8; 8];
    o[..4].copy_from_slice(&v.to_le_bytes());
    o[4..].copy_from_slice(&v.to_be_bytes());
    o
}

fn both16(v: u16) -> [u8; 4] {
    let mut o = [0u8; 4];
    o[..2].copy_from_slice(&v.to_le_bytes());
    o[2..].copy_from_slice(&v.to_be_bytes());
    o
}

fn record(id: &[u8], lba: u32, size: u32, date: &[u8; 7], dir: bool) -> Vec<u8> {
    let mut len = 33 + id.len();
    len += len % 2;
    let mut r = vec![0u8; len];
    r[0] = len as u8;
    r[2..10].copy_from_slice(&both32(lba));
    r[10..18].copy_from_slice(&both32(size));
    r[18..25].copy_from_slice(date);
    r[25] = if dir { 2 } else { 0 };
    r[28..32].copy_from_slice(&both16(1));
    r[32] = id.len() as u8;
    r[33..33 + id.len()].copy_from_slice(id);
    r
}

fn sectors(bytes: u64) -> u64 {
    bytes.div_ceil(SECTOR)
}

struct Dir<'a> {
    node: &'a Node,
    parent: usize,
    kids: Vec<&'a Node>,
    lba: u32,
    size: u32,
}

/// Writes ROOT as an image to OUT, with PVD_FROM's volume fields (names, dates) and the data of source-image files streamed from SRC.
pub fn write(out: &Path, root: &Node, pvd_from: &[u8; 2048], mut src: Option<&mut Iso>) -> io::Result<u64> {
    // directories in path-table order: by level, then by parent, then by name
    let mut dirs: Vec<Dir> = vec![Dir { node: root, parent: 0, kids: vec![], lba: 0, size: 0 }];
    let mut i = 0;
    while i < dirs.len() {
        let Kind::Dir(k) = &dirs[i].node.kind else { unreachable!() };
        let mut kids: Vec<&Node> = k.iter().collect();
        kids.sort_by(|a, b| order(&a.name, &b.name));
        let subs: Vec<&Node> = kids.iter().copied().filter(|n| n.is_dir()).collect();
        dirs[i].kids = kids;
        for s in subs {
            dirs.push(Dir { node: s, parent: i, kids: vec![], lba: 0, size: 0 });
        }
        i += 1;
    }
    // a directory's size: its records packed into sectors without crossing one
    for d in dirs.iter_mut() {
        let mut at = 0u64;
        for len in [34u64, 34].into_iter().chain(d.kids.iter().map(|n| (33 + n.name.len() + (33 + n.name.len()) % 2) as u64)) {
            if at % SECTOR + len > SECTOR {
                at = sectors(at) * SECTOR;
            }
            at += len;
        }
        d.size = (sectors(at) * SECTOR) as u32;
    }
    let mut pt_size = 0u64;
    for (i, d) in dirs.iter().enumerate() {
        let id = if i == 0 { 1 } else { d.node.name.len() };
        pt_size += (8 + id + id % 2) as u64;
    }
    let pt_sectors = sectors(pt_size);
    let (l_pt, m_pt) = (18u64, 18 + pt_sectors);
    let mut next = m_pt + pt_sectors;
    for d in dirs.iter_mut() {
        d.lba = next as u32;
        next += d.size as u64 / SECTOR;
    }
    // file data, in directory order
    // files the source CD stores once for several names keep sharing their data
    let mut starts: HashMap<*const Node, u32> = HashMap::new();
    let mut shared: HashMap<(u32, u32), u32> = HashMap::new();
    let mut stored: Vec<&Node> = vec![];
    for d in &dirs {
        for n in &d.kids {
            let Kind::File(data) = &n.kind else { continue };
            if let Data::Iso { lba, size } = data {
                if let Some(&at) = shared.get(&(*lba, *size)) {
                    starts.insert(*n as *const Node, at);
                    continue;
                }
                shared.insert((*lba, *size), next as u32);
            }
            starts.insert(*n as *const Node, next as u32);
            stored.push(n);
            next += sectors(n.size());
        }
    }
    let by_node: HashMap<*const Node, usize> = dirs.iter().enumerate().map(|(i, d)| (d.node as *const Node, i)).collect();

    let mut w = io::BufWriter::with_capacity(1 << 20, File::create(out)?);
    w.write_all(&[0u8; (16 * SECTOR) as usize])?;
    let mut pvd = *pvd_from;
    pvd[80..88].copy_from_slice(&both32(next as u32));
    pvd[120..124].copy_from_slice(&both16(1));
    pvd[124..128].copy_from_slice(&both16(1));
    pvd[132..140].copy_from_slice(&both32(pt_size as u32));
    pvd[140..144].copy_from_slice(&(l_pt as u32).to_le_bytes());
    pvd[144..148].copy_from_slice(&0u32.to_le_bytes());
    pvd[148..152].copy_from_slice(&(m_pt as u32).to_be_bytes());
    pvd[152..156].copy_from_slice(&0u32.to_be_bytes());
    pvd[156..190].copy_from_slice(&record(&[0], dirs[0].lba, dirs[0].size, &root.date, true));
    w.write_all(&pvd)?;
    let mut term = [0u8; 2048];
    term[0] = 255;
    term[1..6].copy_from_slice(b"CD001");
    term[6] = 1;
    w.write_all(&term)?;
    for little in [true, false] {
        let mut pt = vec![];
        for (i, d) in dirs.iter().enumerate() {
            let id: Vec<u8> = if i == 0 { vec![0] } else { d.node.name.bytes().collect() };
            pt.push(id.len() as u8);
            pt.push(0);
            pt.extend(if little { d.lba.to_le_bytes() } else { d.lba.to_be_bytes() });
            let parent = if i == 0 { 1 } else { d.parent as u16 + 1 };
            pt.extend(if little { parent.to_le_bytes() } else { parent.to_be_bytes() });
            pt.extend(&id);
            if id.len() % 2 == 1 {
                pt.push(0);
            }
        }
        pt.resize((pt_sectors * SECTOR) as usize, 0);
        w.write_all(&pt)?;
    }
    for d in &dirs {
        let parent = &dirs[d.parent];
        let mut buf: Vec<u8> = vec![];
        let push = |buf: &mut Vec<u8>, r: Vec<u8>| {
            if (buf.len() as u64) % SECTOR + r.len() as u64 > SECTOR {
                buf.resize((sectors(buf.len() as u64) * SECTOR) as usize, 0);
            }
            buf.extend(r);
        };
        push(&mut buf, record(&[0], d.lba, d.size, &d.node.date, true));
        push(&mut buf, record(&[1], parent.lba, parent.size, &parent.node.date, true));
        for n in &d.kids {
            let r = if n.is_dir() {
                let sub = &dirs[by_node[&(*n as *const Node)]];
                record(n.name.as_bytes(), sub.lba, sub.size, &n.date, true)
            } else {
                record(n.name.as_bytes(), starts[&(*n as *const Node)], n.size() as u32, &n.date, false)
            };
            push(&mut buf, r);
        }
        buf.resize(d.size as usize, 0);
        w.write_all(&buf)?;
    }
    let pad = [0u8; 2048];
    for n in stored {
        let Kind::File(data) = &n.kind else { continue };
        match data {
            Data::Mem(v) => w.write_all(v)?,
            Data::Iso { lba, size } => src.as_mut().ok_or_else(|| bad("a file of a source image and no source"))?.copy_file(*lba, *size, &mut w)?,
        }
        let tail = (SECTOR - n.size() % SECTOR) % SECTOR;
        w.write_all(&pad[..tail as usize])?;
    }
    w.flush()?;
    Ok(next * SECTOR)
}

/// A primary volume descriptor with only the volume identifier set, for images built from nothing (the tests').
pub fn new_pvd(volume_id: &str) -> [u8; 2048] {
    let mut p = [0u8; 2048];
    p[0] = 1;
    p[1..6].copy_from_slice(b"CD001");
    p[6] = 1;
    p[8..40].fill(b' ');
    p[40..72].fill(b' ');
    p[40..40 + volume_id.len().min(32)].copy_from_slice(&volume_id.as_bytes()[..volume_id.len().min(32)]);
    p[128..130].copy_from_slice(&(SECTOR as u16).to_le_bytes());
    p[130..132].copy_from_slice(&(SECTOR as u16).to_be_bytes());
    p[881] = 1;
    p
}
