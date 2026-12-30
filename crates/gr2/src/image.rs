//! The checker for the user's microcode files: structure, exact length, per-record checksum, and for the
//! full images the SHA-256 and release. Nothing from an image that fails reaches the board.
use file_core::sha256::{sha256, DIGEST_LEN};
use crate::token::RECTCOPY_SLOT;
use gr2_defs::hq2;

pub const CONSTS_OFF: usize = 0xfc;
const TERMINATOR: u16 = 0xffff;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Hq2,
    Ge7,
}

impl Kind {
    pub const fn magic(self) -> u16 {
        match self {
            Kind::Hq2 => 0x965e,
            Kind::Ge7 => 0x966e,
        }
    }

    /// Data bytes in a record: one word for the HQ2, five for the GE7.
    pub const fn data_len(self) -> usize {
        match self {
            Kind::Hq2 => 4,
            Kind::Ge7 => 20,
        }
    }

    /// Words the loader copies from the constants block: the jump table, or the shared-RAM constants.
    pub const fn const_words(self) -> usize {
        match self {
            Kind::Hq2 => 16,
            Kind::Ge7 => 512,
        }
    }

    /// Words of the block the image must hold before its record table.
    const fn block_words(self) -> usize {
        match self {
            Kind::Hq2 => 16,
            Kind::Ge7 => 500,
        }
    }

    const fn record_len(self) -> usize {
        self.data_len() + 6
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    Irix53,
    Irix65,
    /// The console pair inside the Indigo, Indy and Indigo2 kernels' `gr2_tpucode.o`: no `RECTCOPY`.
    KernelConsole,
    /// The console pair inside the Indy and Indigo2 PROMs: carries `RECTCOPY`.
    PromConsole,
}

/// A full image the checker accepts, by length and SHA-256.
#[derive(Clone, Copy, Debug)]
pub struct Known {
    pub kind: Kind,
    pub release: Release,
    pub size: u32,
    pub sha256: [u8; DIGEST_LEN],
}

const fn d(hex: &str) -> [u8; DIGEST_LEN] {
    file_core::blob::digest(hex)
}

/// The hq2.bin and ge7.bin of the IRIX 5.3 and 6.5 media, as the gr2 repository records them.
pub const KNOWN: [Known; 4] = [
    Known { kind: Kind::Hq2, release: Release::Irix65, size: 58682, sha256: d("0c1fbe18d1b451ee32fb81afa4dd85aa86beeee2c5f7fc8b2e33e79e4375fc94") },
    Known { kind: Kind::Ge7, release: Release::Irix65, size: 611432, sha256: d("085d9e923476750673146a517df5847636e7165fb8e7cb4723f7eef07b114729") },
    Known { kind: Kind::Hq2, release: Release::Irix53, size: 57392, sha256: d("94ec5ba56589a66657469ce8f72b2717576196b2210a54160f106c9d5c3fd851") },
    Known { kind: Kind::Ge7, release: Release::Irix53, size: 608390, sha256: d("a9703e817e5de24054b07b44d97afa5d3bc4ee44af97433244a7e6a98be4fc15") },
];

/// The console images of the IRIX 6.5 kernel and of the IP22 and IP24 PROMs, cut out as the gr2 repository's
/// `platforms/express/console-microcode-ip22.md` describes. A pair comes from one source.
pub const CONSOLE_KNOWN: [Known; 4] = [
    Known { kind: Kind::Hq2, release: Release::KernelConsole, size: 3552, sha256: d("71842d493447797ca17fb7a2a87b0476251eada21fd277a08b8131e2ffcf2f22") },
    Known { kind: Kind::Ge7, release: Release::KernelConsole, size: 9142, sha256: d("913f8480dd977c44f075fe34c241de41c8992daeadf89d32f83d1ed643a136fa") },
    Known { kind: Kind::Hq2, release: Release::PromConsole, size: 3762, sha256: d("51ee313776cc6fea646c24e7c3e934ba50f1fd8794dbcaa21d3d0b007558482c") },
    Known { kind: Kind::Ge7, release: Release::PromConsole, size: 10286, sha256: d("0867b4cb28a4aa9984320dc73317208b805b425f0c19a77fe116e5bb6a94f1d9") },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Short,
    Magic { found: u16 },
    DataLen { found: u16 },
    Table { offset: u32 },
    /// The bytes after the table are not a whole number of records plus the terminator.
    Length { got: usize },
    NoTerminator,
    Checksum { record: usize },
    Address { record: usize },
    /// No listed image of this kind has this length.
    NotListed { size: usize },
    HashMismatch,
    /// The two images are from different releases (or console sources).
    MixedReleases,
}

/// A structurally sound image.
#[derive(Clone, Copy, Debug)]
pub struct Image<'a> {
    pub kind: Kind,
    data: &'a [u8],
    table: usize,
    pub records: usize,
}

/// One microstore record: the address and the data words in file order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Record {
    pub addr: u16,
    pub words: [u32; 5],
}

fn be16(d: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([d[at], d[at + 1]])
}

fn be32(d: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

/// A record's checksum: its address and second half-words as numbers plus every data byte, modulo 65536 (gr2
/// `platforms/express/microcode.md`, established over every record of the shipped images).
fn checksum(rec: &[u8]) -> u16 {
    rec[4..].iter().fold(be16(rec, 0).wrapping_add(be16(rec, 2)), |s, &x| s.wrapping_add(x as u16))
}

impl<'a> Image<'a> {
    /// Checks magic, header, exact length, terminator, addresses and every record's checksum.
    pub fn parse(kind: Kind, data: &'a [u8]) -> Result<Self, Error> {
        if data.len() < CONSTS_OFF + 4 * kind.const_words() {
            return Err(Error::Short);
        }
        let magic = be16(data, 0);
        if magic != kind.magic() {
            return Err(Error::Magic { found: magic });
        }
        let dl = be16(data, 0xf8);
        if dl as usize != kind.data_len() {
            return Err(Error::DataLen { found: dl });
        }
        let table = be32(data, 0x0c);
        if (table as usize) < CONSTS_OFF + 4 * kind.block_words() || table as usize > data.len() {
            return Err(Error::Table { offset: table });
        }
        let table = table as usize;
        let (rl, tail) = (kind.record_len(), data.len() - table);
        if tail % rl != 0 || tail < rl {
            return Err(Error::Length { got: data.len() });
        }
        let records = tail / rl - 1;
        if be16(data, table + records * rl) != TERMINATOR {
            return Err(Error::NoTerminator);
        }
        let img = Image { kind, data, table, records };
        let limit = match kind {
            Kind::Hq2 => hq2::ucode_store::COUNT,
            Kind::Ge7 => 0x1_0000,
        };
        for i in 0..records {
            let p = table + i * rl;
            let addr = be16(data, p);
            if addr == TERMINATOR || addr as u32 >= limit {
                return Err(Error::Address { record: i });
            }
            if checksum(&data[p..p + rl - 2]) != be16(data, p + rl - 2) {
                return Err(Error::Checksum { record: i });
            }
        }
        Ok(img)
    }

    /// Word `i` of the constants block (the jump table or the shared-RAM constants).
    pub fn const_word(&self, i: usize) -> u32 {
        be32(self.data, CONSTS_OFF + 4 * i)
    }

    pub fn record(&self, i: usize) -> Record {
        let p = self.table + i * self.kind.record_len();
        let mut words = [0u32; 5];
        for (k, w) in words.iter_mut().enumerate().take(self.kind.data_len() / 4) {
            *w = be32(self.data, p + 4 + 4 * k);
        }
        Record { addr: be16(self.data, p), words }
    }

    /// Whether an HQ2 image carries the copy routine.
    pub fn has_copy(&self) -> bool {
        self.records().any(|r| r.addr as u32 == RECTCOPY_SLOT)
    }

    pub fn records(&self) -> impl Iterator<Item = Record> + '_ {
        (0..self.records).map(|i| self.record(i))
    }
}

/// Checks a full image against a list of known images.
#[derive(Clone, Copy, Debug)]
pub struct Checker<'k> {
    pub known: &'k [Known],
}

impl<'k> Checker<'k> {
    pub const fn new(known: &'k [Known]) -> Self {
        Checker { known }
    }

    /// Length first, then hash, then structure; the release comes from the list entry.
    pub fn full<'a>(&self, kind: Kind, data: &'a [u8]) -> Result<(Image<'a>, Release), Error> {
        let k = self.known.iter().find(|k| k.kind == kind && k.size as usize == data.len()).ok_or(Error::NotListed { size: data.len() })?;
        if sha256(data) != k.sha256 {
            return Err(Error::HashMismatch);
        }
        Ok((Image::parse(kind, data)?, k.release))
    }

    /// The HQ2 and GE7 images as a pair, which must come from one release.
    pub fn pair<'a>(&self, hq2: &'a [u8], ge7: &'a [u8]) -> Result<(Image<'a>, Image<'a>, Release), Error> {
        let (h, rh) = self.full(Kind::Hq2, hq2)?;
        let (g, rg) = self.full(Kind::Ge7, ge7)?;
        if rh != rg {
            return Err(Error::MixedReleases);
        }
        Ok((h, g, rh))
    }
}

/// A console pair the user supplied, checked against [`CONSOLE_KNOWN`]; the source says whether it has `RECTCOPY`.
pub fn console_pair<'a>(hq2: &'a [u8], ge7: &'a [u8]) -> Result<(Image<'a>, Image<'a>, Release), Error> {
    Checker::new(&CONSOLE_KNOWN).pair(hq2, ge7)
}

#[cfg(test)]
pub(crate) mod fixture {
    use super::*;
    use std::vec::Vec;

    /// A synthetic image of the real layout: header, constants block, records, terminator.
    pub fn build(kind: Kind, recs: &[(u16, [u32; 5])]) -> Vec<u8> {
        let rl = kind.record_len();
        let mut v = std::vec![0u8; 0x8cc];
        v[0..2].copy_from_slice(&kind.magic().to_be_bytes());
        v[2..4].copy_from_slice(&1u16.to_be_bytes());
        v[0x0c..0x10].copy_from_slice(&0x8ccu32.to_be_bytes());
        v[0xf8..0xfa].copy_from_slice(&(kind.data_len() as u16).to_be_bytes());
        for i in 0..512usize.min((0x8cc - CONSTS_OFF) / 4) {
            v[CONSTS_OFF + 4 * i..CONSTS_OFF + 4 * i + 4].copy_from_slice(&(0x1000_0000 + i as u32).to_be_bytes());
        }
        for (a, w) in recs {
            let mut r = std::vec![0u8; rl];
            r[0..2].copy_from_slice(&a.to_be_bytes());
            r[2..4].copy_from_slice(&1u16.to_be_bytes());
            for k in 0..kind.data_len() / 4 {
                r[4 + 4 * k..8 + 4 * k].copy_from_slice(&w[k].to_be_bytes());
            }
            let sum = checksum(&r[..rl - 2]);
            r[rl - 2..].copy_from_slice(&sum.to_be_bytes());
            v.extend_from_slice(&r);
        }
        let mut t = std::vec![0u8; rl];
        t[0..2].copy_from_slice(&TERMINATOR.to_be_bytes());
        v.extend_from_slice(&t);
        v
    }

    pub fn hq2_recs() -> [(u16, [u32; 5]); 3] {
        [(0, [0x1111_1111, 0, 0, 0, 0]), (7, [0x2222_2222, 0, 0, 0, 0]), (5, [0x3333_3333, 0, 0, 0, 0])]
    }

    pub fn ge7_recs() -> [(u16, [u32; 5]); 2] {
        [(0, [1, 2, 3, 4, 5]), (0x102, [0x0a0b_0c0d, 0x1020_3040, 0xdead_beef, 0x7f, 0x03df_ffff])]
    }

    pub fn known_for(kind: Kind, release: Release, img: &[u8]) -> Known {
        Known { kind, release, size: img.len() as u32, sha256: sha256(img) }
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::*;
    use super::*;

    #[test]
    fn the_real_list_has_the_four_published_images() {
        assert_eq!(KNOWN.iter().filter(|k| k.release == Release::Irix65).count(), 2);
        assert_eq!(KNOWN[1].size, 611_432);
        assert_eq!(KNOWN[0].sha256[0], 0x0c);
        assert_eq!(KNOWN[3].sha256[31], 0x15);
    }

    #[test]
    fn a_listed_synthetic_image_passes_and_names_its_release() {
        let img = build(Kind::Ge7, &ge7_recs());
        let k = [known_for(Kind::Ge7, Release::Irix65, &img)];
        let (im, rel) = Checker::new(&k).full(Kind::Ge7, &img).unwrap();
        assert_eq!((im.records, rel), (2, Release::Irix65));
        assert_eq!(im.record(1).addr, 0x102);
        assert_eq!(im.record(1).words[2], 0xdead_beef);
    }

    #[test]
    fn short_long_and_wrong_hash_images_are_refused() {
        let img = build(Kind::Hq2, &hq2_recs());
        let k = [known_for(Kind::Hq2, Release::Irix53, &img)];
        let c = Checker::new(&k);
        assert_eq!(c.full(Kind::Hq2, &img[..img.len() - 10]).err(), Some(Error::NotListed { size: img.len() - 10 }));
        let mut long = img.clone();
        long.extend_from_slice(&[0; 10]);
        assert_eq!(c.full(Kind::Hq2, &long).err(), Some(Error::NotListed { size: img.len() + 10 }));
        let mut bad = img.clone();
        bad[0x500] ^= 1;
        assert_eq!(c.full(Kind::Hq2, &bad).err(), Some(Error::HashMismatch));
        assert_eq!(c.full(Kind::Ge7, &img).err(), Some(Error::NotListed { size: img.len() }));
    }

    #[test]
    fn structure_faults_are_named() {
        let img = build(Kind::Ge7, &ge7_recs());
        let mut m = img.clone();
        m[1] ^= 0xff;
        assert!(matches!(Image::parse(Kind::Ge7, &m), Err(Error::Magic { .. })));
        let mut c = img.clone();
        c[0x8cc + 4] ^= 1;
        assert_eq!(Image::parse(Kind::Ge7, &c).err(), Some(Error::Checksum { record: 0 }));
        let mut t = img.clone();
        let n = t.len();
        t[n - 26] = 0;
        assert_eq!(Image::parse(Kind::Ge7, &t).err(), Some(Error::NoTerminator));
        assert_eq!(Image::parse(Kind::Ge7, &img[..img.len() - 1]).err(), Some(Error::Length { got: img.len() - 1 }));
        assert_eq!(Image::parse(Kind::Ge7, &img[..100]).err(), Some(Error::Short));
        let hq = build(Kind::Hq2, &[(0x2000, [0; 5])]);
        assert_eq!(Image::parse(Kind::Hq2, &hq).err(), Some(Error::Address { record: 0 }));
    }

    #[test]
    fn a_record_is_summed_with_its_address_as_a_number_not_as_two_bytes() {
        // addresses above 255 are where the two readings differ: 0x0191 + 1 + 0x62 + 0x01 = 0x01f5
        let mut img = build(Kind::Hq2, &[(0x191, [0x0000_6201, 0, 0, 0, 0])]);
        let at = 0x8cc + 8;
        assert_eq!(img[at..at + 2], [0x01, 0xf5]);
        assert!(Image::parse(Kind::Hq2, &img).is_ok());
        img[at + 1] ^= 1;
        assert_eq!(Image::parse(Kind::Hq2, &img).err(), Some(Error::Checksum { record: 0 }));
    }

    #[test]
    fn a_pair_must_come_from_one_release() {
        let (h, g) = (build(Kind::Hq2, &hq2_recs()), build(Kind::Ge7, &ge7_recs()));
        let same = [known_for(Kind::Hq2, Release::Irix65, &h), known_for(Kind::Ge7, Release::Irix65, &g)];
        assert!(Checker::new(&same).pair(&h, &g).is_ok());
        let mixed = [known_for(Kind::Hq2, Release::Irix53, &h), known_for(Kind::Ge7, Release::Irix65, &g)];
        assert_eq!(Checker::new(&mixed).pair(&h, &g).err(), Some(Error::MixedReleases));
    }

    #[test]
    fn the_console_list_has_a_kernel_pair_and_a_prom_pair() {
        let of = |r| CONSOLE_KNOWN.iter().filter(|k| k.release == r).map(|k| (k.kind, k.size)).collect::<std::vec::Vec<_>>();
        assert_eq!(of(Release::KernelConsole), [(Kind::Hq2, 3552), (Kind::Ge7, 9142)]);
        assert_eq!(of(Release::PromConsole), [(Kind::Hq2, 3762), (Kind::Ge7, 10286)]);
    }

    #[test]
    fn an_unlisted_console_image_is_refused_even_when_well_formed() {
        let (h, g) = (build(Kind::Hq2, &hq2_recs()), build(Kind::Ge7, &ge7_recs()));
        assert_eq!(console_pair(&h, &g).err(), Some(Error::NotListed { size: h.len() }));
    }
}
