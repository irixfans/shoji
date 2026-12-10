//! The miniport's microcode check: the wire layout and the whole check of the user's `hq2.bin` and `ge7.bin`, done before
//! anything could reach the board. The caller supplies the file reader and the buffers, so this runs on the host and the
//! miniport only adds the NT file calls. Starting the full images needs the host's graphics reset, which the miniport cannot
//! reach (the HAL owns it), so a pass here means only that the files are the supported pair.
use crate::image::{Checker, Error as ImageError, Known, KNOWN};

/// `CTL_CODE(FILE_DEVICE_VIDEO, 0x806, METHOD_BUFFERED, FILE_WRITE_ACCESS)`.
pub const IOCTL_CHECK_UCODE: u32 = 0x0023_a018;
pub const REQUEST_VERSION: u32 = 1;
/// The longest directory name, in UTF-16 units.
pub const MAX_DIR_CHARS: usize = 260;
pub const PATH_CHARS: usize = MAX_DIR_CHARS + 32;
const HEADER_BYTES: usize = 8;
const HQ_NAME: &str = "hq2.bin";
const GE_NAME: &str = "ge7.bin";

/// One byte more than the largest supported file, so a longer file reads as too long.
pub const HQ_BUFFER_BYTES: usize = 58_682 + 1;
pub const GE_BUFFER_BYTES: usize = 611_432 + 1;

/// The IRIX 6.5 pair only: the 5.3 images differ above GE7 address 1363 and in a slot's operand count, so the one pair the
/// token catalogue was read from is the one supported.
const SUPPORTED: [Known; 2] = [KNOWN[0], KNOWN[1]];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Outcome {
    /// Both files are the supported pair and the board was not touched.
    Verified = 0,
    BadRequest = 1,
    /// The request ran above PASSIVE_LEVEL, where the file calls are not allowed.
    WrongIrql = 2,
    OutOfMemory = 3,
    FileUnreadable = 4,
    /// The length matches no supported image.
    NotListed = 5,
    HashMismatch = 6,
    /// The hash matched but the structure is not an image.
    BadStructure = 7,
    /// Each file is listed but they come from different releases.
    MixedReleases = 8,
}

/// `file` is 1 for `hq2.bin` and 2 for `ge7.bin` where an outcome is about one file; `detail` is an NT status for
/// `FileUnreadable`; the counts are set for `Verified`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CheckReply {
    pub outcome: u32,
    pub detail: u32,
    pub file: u32,
    pub hq_records: u32,
    pub ge_records: u32,
}

impl CheckReply {
    pub fn refused(outcome: Outcome) -> Self {
        CheckReply { outcome: outcome as u32, ..Default::default() }
    }

    fn about(outcome: Outcome, file: u32, detail: u32) -> Self {
        CheckReply { outcome: outcome as u32, file, detail, ..Default::default() }
    }
}

/// The request: a version word, then the directory as UTF-16 counted in bytes, little-endian as NT writes it.
#[derive(Clone, Debug)]
pub struct Request {
    dir: [u16; MAX_DIR_CHARS],
    dir_len: usize,
}

impl Request {
    pub fn parse(input: &[u8]) -> Result<Request, Outcome> {
        let word = |at: usize| u32::from_le_bytes([input[at], input[at + 1], input[at + 2], input[at + 3]]);
        if input.len() < HEADER_BYTES {
            return Err(Outcome::BadRequest);
        }
        let dir_bytes = word(4) as usize;
        if word(0) != REQUEST_VERSION || dir_bytes % 2 != 0 || dir_bytes == 0 || dir_bytes / 2 > MAX_DIR_CHARS || input.len() - HEADER_BYTES < dir_bytes {
            return Err(Outcome::BadRequest);
        }
        let mut dir = [0u16; MAX_DIR_CHARS];
        for (i, c) in input[HEADER_BYTES..HEADER_BYTES + dir_bytes].chunks_exact(2).enumerate() {
            dir[i] = u16::from_le_bytes([c[0], c[1]]);
        }
        Ok(Request { dir, dir_len: dir_bytes / 2 })
    }

    /// Writes a request for a caller to send; `None` when the directory is empty or too long or `out` is too small.
    pub fn encode(dir: &[u16], out: &mut [u8]) -> Option<usize> {
        let n = HEADER_BYTES + 2 * dir.len();
        if dir.is_empty() || dir.len() > MAX_DIR_CHARS || out.len() < n {
            return None;
        }
        out[0..4].copy_from_slice(&REQUEST_VERSION.to_le_bytes());
        out[4..8].copy_from_slice(&(2 * dir.len() as u32).to_le_bytes());
        for (i, c) in dir.iter().enumerate() {
            out[HEADER_BYTES + 2 * i..HEADER_BYTES + 2 * i + 2].copy_from_slice(&c.to_le_bytes());
        }
        Some(n)
    }

    pub fn dir(&self) -> &[u16] {
        &self.dir[..self.dir_len]
    }
}

/// Reads a whole file by NT object path into `buf`, returning the length read or the NT status.
pub trait Files {
    fn read(&mut self, path: &[u16], buf: &mut [u8]) -> Result<usize, u32>;
}

pub struct Buffers<'a> {
    pub hq: &'a mut [u8],
    pub ge: &'a mut [u8],
}

/// `dir`, a backslash if it has none at its end, then `name`; `None` when it does not fit `out`.
fn join_path(dir: &[u16], name: &str, out: &mut [u16; PATH_CHARS]) -> Option<usize> {
    let sep = dir.last() != Some(&(b'\\' as u16));
    let n = dir.len() + sep as usize + name.len();
    if n > PATH_CHARS {
        return None;
    }
    out[..dir.len()].copy_from_slice(dir);
    if sep {
        out[dir.len()] = b'\\' as u16;
    }
    for (i, c) in name.bytes().enumerate() {
        out[dir.len() + sep as usize + i] = c as u16;
    }
    Some(n)
}

fn fetch<'b, F: Files>(files: &mut F, dir: &[u16], name: &str, buf: &'b mut [u8], which: u32) -> Result<&'b [u8], CheckReply> {
    let mut path = [0u16; PATH_CHARS];
    let n = join_path(dir, name, &mut path).ok_or(CheckReply::refused(Outcome::BadRequest))?;
    let got = files.read(&path[..n], buf).map_err(|st| CheckReply::about(Outcome::FileUnreadable, which, st))?;
    Ok(&buf[..got.min(buf.len())])
}

fn refuse(e: ImageError, file: u32) -> CheckReply {
    let o = match e {
        ImageError::NotListed { .. } => Outcome::NotListed,
        ImageError::HashMismatch => Outcome::HashMismatch,
        _ => Outcome::BadStructure,
    };
    CheckReply::about(o, file, 0)
}

/// Reads both files and checks each against the supported list; a refusal names the file.
pub fn check<F: Files>(files: &mut F, bufs: Buffers, req: &Request) -> CheckReply {
    check_with(&SUPPORTED, files, bufs, req)
}

pub fn check_with<F: Files>(known: &[Known], files: &mut F, bufs: Buffers, req: &Request) -> CheckReply {
    let hq = match fetch(files, req.dir(), HQ_NAME, bufs.hq, 1) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let ge = match fetch(files, req.dir(), GE_NAME, bufs.ge, 2) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let c = Checker::new(known);
    let (h, g, same) = match (c.full(crate::image::Kind::Hq2, hq), c.full(crate::image::Kind::Ge7, ge)) {
        (Err(e), _) => return refuse(e, 1),
        (_, Err(e)) => return refuse(e, 2),
        (Ok((h, rh)), Ok((g, rg))) => (h, g, rh == rg),
    };
    // a pair from two releases is not what the token catalogue was read from
    if !same {
        return CheckReply::about(Outcome::MixedReleases, 0, 0);
    }
    CheckReply { outcome: Outcome::Verified as u32, hq_records: h.records as u32, ge_records: g.records as u32, ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::fixture::*;
    use crate::image::{Kind, Release};
    use std::string::String;
    use std::vec::Vec;

    struct Disk {
        files: Vec<(String, Vec<u8>)>,
        asked: Vec<String>,
    }

    impl Files for Disk {
        fn read(&mut self, path: &[u16], buf: &mut [u8]) -> Result<usize, u32> {
            let p = String::from_utf16(path).unwrap();
            self.asked.push(p.clone());
            let (_, d) = self.files.iter().find(|(n, _)| *n == p).ok_or(0xC000_0034u32)?;
            let n = d.len().min(buf.len());
            buf[..n].copy_from_slice(&d[..n]);
            Ok(n)
        }
    }

    fn req(dir: &str) -> Request {
        let u: Vec<u16> = dir.encode_utf16().collect();
        let mut b = std::vec![0u8; 8 + 2 * u.len()];
        Request::encode(&u, &mut b).unwrap();
        Request::parse(&b).unwrap()
    }

    fn run(known: &[Known], disk: &mut Disk, dir: &str) -> CheckReply {
        let (mut hq, mut ge) = (std::vec![0u8; 4096], std::vec![0u8; 4096]);
        check_with(known, disk, Buffers { hq: &mut hq, ge: &mut ge }, &req(dir))
    }

    fn pair() -> (Vec<u8>, Vec<u8>) {
        (build(Kind::Hq2, &hq2_recs()), build(Kind::Ge7, &ge7_recs()))
    }

    fn disk(h: &[u8], g: &[u8], dir: &str) -> Disk {
        Disk { files: std::vec![(std::format!("{dir}hq2.bin"), h.to_vec()), (std::format!("{dir}ge7.bin"), g.to_vec())], asked: Vec::new() }
    }

    #[test]
    fn a_listed_pair_from_one_release_verifies_and_the_paths_are_the_directory_plus_the_names() {
        let (h, g) = pair();
        let known = [known_for(Kind::Hq2, Release::Irix65, &h), known_for(Kind::Ge7, Release::Irix65, &g)];
        let mut d = disk(&h, &g, "\\SystemRoot\\gr2\\");
        let r = run(&known, &mut d, "\\SystemRoot\\gr2");
        assert_eq!(r, CheckReply { outcome: Outcome::Verified as u32, hq_records: 3, ge_records: 2, ..Default::default() });
        assert_eq!(d.asked, ["\\SystemRoot\\gr2\\hq2.bin", "\\SystemRoot\\gr2\\ge7.bin"]);
        // a trailing backslash is not doubled
        let mut d = disk(&h, &g, "\\SystemRoot\\gr2\\");
        assert_eq!(run(&known, &mut d, "\\SystemRoot\\gr2\\").outcome, Outcome::Verified as u32);
    }

    #[test]
    fn the_supported_list_is_the_65_pair_only_and_two_releases_do_not_mix() {
        assert!(SUPPORTED.iter().all(|k| k.release == Release::Irix65));
        let (h, g) = pair();
        let known = [known_for(Kind::Hq2, Release::Irix65, &h), known_for(Kind::Ge7, Release::Irix53, &g)];
        let r = run(&known, &mut disk(&h, &g, "\\d\\"), "\\d");
        assert_eq!((r.outcome, r.hq_records), (Outcome::MixedReleases as u32, 0));
    }

    #[test]
    fn each_failure_names_the_file_and_nothing_reads_past_it() {
        let (h, g) = pair();
        let known = [known_for(Kind::Hq2, Release::Irix65, &h), known_for(Kind::Ge7, Release::Irix65, &g)];
        let mut missing = Disk { files: Vec::new(), asked: Vec::new() };
        assert_eq!(run(&known, &mut missing, "\\d"), CheckReply { outcome: Outcome::FileUnreadable as u32, file: 1, detail: 0xC000_0034, ..Default::default() });
        assert_eq!(missing.asked.len(), 1);
        let mut bad = g.clone();
        bad[0x500] ^= 1;
        let r = run(&known, &mut disk(&h, &bad, "\\d\\"), "\\d");
        assert_eq!((r.outcome, r.file), (Outcome::HashMismatch as u32, 2));
        let r = run(&known, &mut disk(&h[..h.len() - 4], &g, "\\d\\"), "\\d");
        assert_eq!((r.outcome, r.file), (Outcome::NotListed as u32, 1));
        // a file that is listed by hash but is not an image
        let mut junk = h.clone();
        junk[0] ^= 0xff;
        let known = [known_for(Kind::Hq2, Release::Irix65, &junk), known_for(Kind::Ge7, Release::Irix65, &g)];
        let r = run(&known, &mut disk(&junk, &g, "\\d\\"), "\\d");
        assert_eq!((r.outcome, r.file), (Outcome::BadStructure as u32, 1));
    }

    #[test]
    fn a_malformed_request_is_refused_and_a_round_trip_keeps_the_directory() {
        assert_eq!(Request::parse(&[0; 4]).err(), Some(Outcome::BadRequest));
        let mut ok = std::vec![0u8; 12];
        Request::encode(&[0x5c, 0x61], &mut ok).unwrap();
        assert_eq!(Request::parse(&ok).unwrap().dir(), [0x5c, 0x61]);
        let mut wrong = ok.clone();
        wrong[0] = 2;
        assert_eq!(Request::parse(&wrong).err(), Some(Outcome::BadRequest));
        let mut odd = ok.clone();
        odd[4] = 3;
        assert_eq!(Request::parse(&odd).err(), Some(Outcome::BadRequest));
        assert_eq!(Request::parse(&ok[..10]).err(), Some(Outcome::BadRequest));
        assert!(Request::encode(&[], &mut ok).is_none());
    }

    #[test]
    fn the_buffers_hold_one_byte_more_than_the_largest_supported_file() {
        assert_eq!((HQ_BUFFER_BYTES, GE_BUFFER_BYTES), (SUPPORTED[0].size as usize + 1, SUPPORTED[1].size as usize + 1));
    }
}
