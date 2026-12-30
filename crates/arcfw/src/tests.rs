use crate::disk::{read_bytes, write_bytes, Disk, MAX_SECTOR};
use crate::env::Volatile;
use crate::fat::Vol;
use crate::iso::Iso;
use crate::ramdisk::RamDisk;
use crate::memdesc::{EXCEPTION_BLOCK, FIRMWARE_PERMANENT, FIRMWARE_TEMPORARY, SYSTEM_PARAMETER_BLOCK};
use crate::stage::{Layout, Platform, Stage};
use crate::status::*;
use crate::testutil::*;
use crate::tree::*;
use std::vec::Vec;

fn pattern(n: usize, seed: u8) -> Vec<u8> {
    (0..n).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed).wrapping_add((i >> 8) as u8)).collect()
}

fn s() -> [u8; MAX_SECTOR] {
    [0; MAX_SECTOR]
}

fn read_all(v: &mut Vol, d: &mut MemDisk, path: &[u8]) -> Vec<u8> {
    let mut sc = s();
    let mut e = v.lookup(d, &mut sc, path).unwrap();
    let mut out = std::vec![0u8; e.size as usize];
    assert_eq!(v.read(d, &mut sc, &mut e, 0, &mut out).unwrap(), out.len());
    out
}

#[test]
fn byte_reads_cross_sector_edges_and_stop_at_the_end() {
    let data = pattern(4096, 1);
    let mut d = MemDisk { ss: 512, data: data.clone(), reads: 0 };
    let mut sc = s();
    for (off, n) in [(0, 512), (100, 62), (511, 2), (500, 1100), (1, 4095), (4090, 100)] {
        let mut b = std::vec![0u8; n];
        let got = read_bytes(&mut d, off, &mut b, &mut sc).unwrap();
        let end = (off as usize + n).min(4096);
        assert_eq!(&b[..got], &data[off as usize..end], "off {off} len {n}");
    }
    assert_eq!(read_bytes(&mut d, 4096, &mut [0; 4], &mut sc).unwrap(), 0);
}

#[test]
fn a_ragged_write_keeps_the_neighbouring_bytes() {
    let mut d = MemDisk { ss: 512, data: pattern(2048, 2), reads: 0 };
    let before = d.data.clone();
    let mut sc = s();
    assert_eq!(write_bytes(&mut d, 500, &[9; 30], &mut sc).unwrap(), 30);
    assert_eq!(&d.data[500..530], &[9; 30]);
    assert_eq!(&d.data[..500], &before[..500]);
    assert_eq!(&d.data[530..], &before[530..]);
}

fn fat_cases() -> Vec<(u32, u32, u32, bool)> {
    // bits, clusters, sectors per cluster, scattered
    std::vec![(12, 200, 1, false), (12, 200, 1, true), (16, 5000, 2, false), (16, 5000, 2, true), (32, 66000, 1, false), (32, 66000, 1, true)]
}

#[test]
fn fat_files_read_back_whole_and_in_pieces() {
    for (bits, clusters, spc, scatter) in fat_cases() {
        let big = pattern(5000, 3);
        let small = pattern(70, 4);
        let img = mkfat(bits, clusters, spc, scatter, &[("\\os\\winnt40\\osloader.exe", &big), ("\\os\\hal.dll", &small), ("\\boot.ini", b"x")]);
        let mut d = MemDisk { ss: 512, data: img, reads: 0 };
        let mut sc = s();
        let mut v = Vol::mount(&mut d, &mut sc, 0).unwrap();
        assert_eq!(read_all(&mut v, &mut d, b"\\os\\winnt40\\osloader.exe"), big, "{bits} {scatter}");
        assert_eq!(read_all(&mut v, &mut d, b"\\OS\\HAL.DLL"), small);
        let mut e = v.lookup(&mut d, &mut sc, b"\\os\\winnt40\\osloader.exe").unwrap();
        for (off, n) in [(0u64, 17usize), (17, 1000), (1017, 1), (2047, 2049), (4999, 10), (5000, 4)] {
            let mut b = std::vec![0u8; n];
            let got = v.read(&mut d, &mut sc, &mut e, off, &mut b).unwrap();
            assert_eq!(&b[..got], &big[off as usize..(off as usize + n).min(5000)], "{bits} off {off}");
        }
        // backwards after a forward read must not trust the hint
        let mut b = [0u8; 8];
        v.read(&mut d, &mut sc, &mut e, 3, &mut b).unwrap();
        assert_eq!(&b, &big[3..11]);
    }
}

#[test]
fn fat_lookup_reports_what_is_missing() {
    let img = mkfat(16, 5000, 2, false, &[("\\a\\b.txt", b"hi")]);
    let mut d = MemDisk { ss: 512, data: img, reads: 0 };
    let mut sc = s();
    let mut v = Vol::mount(&mut d, &mut sc, 0).unwrap();
    assert_eq!(v.lookup(&mut d, &mut sc, b"\\a\\nope").err(), Some(ENOENT));
    assert_eq!(v.lookup(&mut d, &mut sc, b"\\a\\b.txt\\x").err(), Some(ENOTDIR));
    assert_eq!(v.lookup(&mut d, &mut sc, b"\\toolongname.txt").err(), Some(ENOENT));
}

#[test]
fn a_contiguous_file_is_read_in_a_few_disk_reads() {
    let big = pattern(200_000, 5);
    let img = mkfat(16, 5000, 8, false, &[("\\k.exe", &big)]);
    let mut d = MemDisk { ss: 512, data: img, reads: 0 };
    let mut sc = s();
    let mut v = Vol::mount(&mut d, &mut sc, 0).unwrap();
    let mut e = v.lookup(&mut d, &mut sc, b"\\k.exe").unwrap();
    d.reads = 0;
    let mut out = std::vec![0u8; big.len()];
    v.read(&mut d, &mut sc, &mut e, 0, &mut out).unwrap();
    assert_eq!(out, big);
    assert!(d.reads < 12, "{} disk reads for a contiguous file", d.reads);
}

#[test]
fn a_non_fat_sector_is_not_mounted() {
    let mut d = MemDisk { ss: 512, data: std::vec![0; 4096], reads: 0 };
    assert_eq!(Vol::mount(&mut d, &mut s(), 0).err(), Some(ENODEV));
}

#[test]
fn iso_finds_files_by_their_version_suffixed_names() {
    let img = mkiso(&[("\\mips\\setupldr", b"LDR"), ("\\mips\\ntoskrnl.exe", &pattern(5000, 6))]);
    let mut d = MemDisk { ss: 2048, data: img, reads: 0 };
    let mut sc = s();
    let iso = Iso::mount(&mut d, &mut sc).unwrap();
    let e = iso.lookup(&mut d, &mut sc, b"\\mips\\setupldr").unwrap();
    let mut b = [0u8; 3];
    assert_eq!(iso.read(&mut d, &mut sc, &e, 0, &mut b).unwrap(), 3);
    assert_eq!(&b, b"LDR");
    let e = iso.lookup(&mut d, &mut sc, b"\\MIPS\\NTOSKRNL.EXE").unwrap();
    let mut b = [0u8; 100];
    iso.read(&mut d, &mut sc, &e, 4950, &mut b).unwrap();
    assert_eq!(&b[..50], &pattern(5000, 6)[4950..]);
    assert_eq!(iso.lookup(&mut d, &mut sc, b"\\mips\\nope").err(), Some(ENOENT));
}

/// The real NT CD, when the mirror is mounted: `\mips\setupldr` is the loader the Jazz trace used.
#[test]
fn the_nt_cd_has_setupldr_where_the_loaders_look() {
    let Ok(p) = std::env::var("NT_ISO") else {
        std::eprintln!("skipped: NT_ISO does not name the NT CD");
        return;
    };
    let Ok(data) = std::fs::read(&p) else {
        std::eprintln!("skipped: no NT CD at {p}");
        return;
    };
    let mut d = MemDisk { ss: 2048, data, reads: 0 };
    let mut sc = s();
    let iso = Iso::mount(&mut d, &mut sc).unwrap();
    let e = iso.lookup(&mut d, &mut sc, b"\\mips\\setupldr").unwrap();
    let mut h = [0u8; 2];
    iso.read(&mut d, &mut sc, &e, 0, &mut h).unwrap();
    assert_eq!(u16::from_le_bytes(h), 0x166, "little-endian MIPS ECOFF");
    assert!(iso.lookup(&mut d, &mut sc, b"\\mips\\osloader.ex_").is_ok());
}

// ---- the stage over a machine with an NT disk and a CD

const RAM_PAGES: u32 = 2048;

fn layout() -> Layout {
    Layout {
        ram_pages: RAM_PAGES,
        ram_cap_pages: crate::memdesc::RAM_CAP_PAGES,
        fixed: [
            (0, 1, EXCEPTION_BLOCK),
            (1, 2, SYSTEM_PARAMETER_BLOCK),
            (2, 4, FIRMWARE_TEMPORARY),
            (4, 6, FIRMWARE_PERMANENT),
            (6, 0x60, FIRMWARE_TEMPORARY),
            (0, 0, 0),
            (0, 0, 0),
            (0, 0, 0),
        ],
        nfixed: 5,
        extra: (0, 0),
    }
}

/// A tiny ECOFF program: text at 0x80600000.
fn program() -> Vec<u8> {
    let data = pattern(3000, 7);
    let mut f = std::vec![0u8; 20 + 56 + 40];
    f[0..2].copy_from_slice(&0x166u16.to_le_bytes());
    f[2..4].copy_from_slice(&1u16.to_le_bytes());
    f[16..18].copy_from_slice(&56u16.to_le_bytes());
    f[36..40].copy_from_slice(&0x8060_0010u32.to_le_bytes());
    let sc = 20 + 56;
    f[sc + 12..sc + 16].copy_from_slice(&0x8060_0000u32.to_le_bytes());
    f[sc + 16..sc + 20].copy_from_slice(&(data.len() as u32).to_le_bytes());
    let n = f.len() as u32;
    f[sc + 20..sc + 24].copy_from_slice(&n.to_le_bytes());
    f[sc + 36..sc + 40].copy_from_slice(&0x20u32.to_le_bytes());
    f.extend_from_slice(&data);
    f
}

fn machine() -> (Stage, Fake) {
    let sys = mkfat(16, 5000, 2, false, &[("\\os\\winnt40\\osloader.exe", &program()), ("\\os\\winnt40\\hal.dll", b"HAL")]);
    let os = mkfat(16, 5000, 2, true, &[("\\WINNT\\system32\\ntoskrnl.exe", &pattern(9000, 8)), ("\\WINNT\\system32\\config\\system", &pattern(3000, 9))]);
    machine_on(mkdisk(&[&sys, &os]), mkiso(&[("\\mips\\setupldr", &program())]))
}

fn machine_on(hd: Vec<u8>, cd: Vec<u8>) -> (Stage, Fake) {
    let mut st = Stage::new(layout());
    let sys_n = st.tree.add(None, SYSTEM, ARC_SYSTEM, 0, 0, "SGI-IP27", &[]).unwrap();
    let scsi = st.tree.add(Some(sys_n), ADAPTER, SCSI_ADAPTER, 0, 0, "QL10WNT", &[]).unwrap();
    let c1 = st.tree.add(Some(scsi), CONTROLLER, DISK_CONTROLLER, 0, 1, "", &[]).unwrap();
    let hd_n = st.tree.add(Some(c1), PERIPHERAL, DISK_PERIPHERAL, INPUT | OUTPUT, 0, "QEMU HARDDISK", &[]).unwrap();
    st.tree.set_disk(hd_n, 0);
    let c4 = st.tree.add(Some(scsi), CONTROLLER, CDROM_CONTROLLER, 0, 4, "", &[]).unwrap();
    let cd_n = st.tree.add(Some(c4), PERIPHERAL, FLOPPY_PERIPHERAL, READ_ONLY, 0, "QEMU CD-ROM", &[]).unwrap();
    st.tree.set_disk(cd_n, 1);
    st.link(0x8000_4000);
    let p = Fake::new(std::vec![MemDisk { ss: 512, data: hd, reads: 0 }, MemDisk { ss: 2048, data: cd, reads: 0 }]);
    (st, p)
}

const LOADER: &[u8] = b"scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe";

#[test]
#[should_panic(expected = "tree not empty before it is built: 1 nodes")]
fn a_tree_that_is_not_empty_is_named_before_the_first_add() {
    let mut t = Tree::new();
    t.add(None, SYSTEM, ARC_SYSTEM, 0, 0, "SGI-IP35", &[0; 88]).unwrap();
    t.assert_empty();
}

#[test]
fn a_fresh_tree_takes_the_platform_block_on_the_system_node() {
    let mut t = Tree::new();
    t.assert_empty();
    assert_eq!(t.add(None, SYSTEM, ARC_SYSTEM, 0, 0, "SGI-IP35", &[0; 88]), Some(0));
}

#[test]
#[should_panic(expected = "stage data overwritten: next_fat at")]
fn a_clobbered_fat_slot_counter_names_its_address() {
    let (mut st, mut p) = machine();
    st.next_fat = 0xa000_9a5c;
    let _ = st.open(&mut p, LOADER, 0);
}

#[test]
fn osloader_opens_reads_seeks_and_loads_from_the_system_partition() {
    let (mut st, mut p) = machine();
    let id = st.open(&mut p, LOADER, 0).unwrap();
    assert!(id >= 2, "ids 0 and 1 are the console's");
    let mut b = [0u8; 62];
    assert_eq!(st.seek(id, 100, 0), ESUCCESS);
    assert_eq!(st.read(&mut p, id, &mut b).unwrap(), 62);
    assert_eq!(st.seek(id, 99_999, 0), EINVAL);
    assert_eq!(st.close(id), ESUCCESS);
    let img = st.load(&mut p, LOADER).unwrap();
    assert_eq!((img.low, img.entry), (0x8060_0000, 0x8060_0010));
    assert_eq!(&p.ram[0x60_0000..0x60_0003], &program()[20 + 56 + 40..][..3]);
    // the loaded pages are now a LoadedProgram in the list
    assert!(st.mem.list().iter().any(|d| d.typ == 4 && d.base == 0x600));
}

#[test]
fn a_program_may_not_load_over_the_stage() {
    let (mut st, mut p) = machine();
    let mut f = program();
    f[20 + 56 + 12..20 + 56 + 16].copy_from_slice(&0x8000_2000u32.to_le_bytes());
    let sys = mkfat(16, 5000, 2, false, &[("\\os\\winnt40\\osloader.exe", &f)]);
    p.disks[0] = MemDisk { ss: 512, data: mkdisk(&[&sys]), reads: 0 };
    assert_eq!(st.load(&mut p, LOADER).err(), Some(ENOMEM));
}

#[test]
fn logical_drives_follow_the_primaries_and_the_extended_partition_is_not_one() {
    let sys = mkfat(12, 200, 1, false, &[("\\os\\winnt40\\osloader.exe", &program())]);
    let a = mkfat(16, 5000, 2, false, &[("\\WINNT\\system32\\ntoskrnl.exe", &pattern(9000, 3))]);
    let b = mkfat(16, 5000, 2, false, &[("\\X.TXT", &pattern(100, 4))]);
    let (mut st, mut p) = machine_on(mkdisk_ext(&sys, &[&a, &b]), mkiso(&[("\\mips\\setupldr", &program())]));
    let kernel = b"scsi(0)disk(1)rdisk(0)partition(2)\\WINNT\\system32\\ntoskrnl.exe";
    let id = st.open(&mut p, kernel, 0).unwrap();
    assert_eq!(st.info(id).unwrap().end, 9000);
    assert!(st.open(&mut p, b"scsi(0)disk(1)rdisk(0)partition(3)\\X.TXT", 0).is_ok(), "the second logical drive is partition 3");
    assert_eq!(st.open(&mut p, b"scsi(0)disk(1)rdisk(0)partition(4)", 0).err(), Some(ENOENT));
    // first boot finds the NT layout across a primary and a logical drive
    st.env.set(b"OSLOADER", b"sash");
    assert!(st.derive_boot(&mut p, &mut Volatile));
    assert_eq!(st.env.get(b"OSLOADPARTITION"), Some(&b"scsi(0)disk(1)rdisk(0)partition(2)"[..]));
}

#[test]
fn partition_zero_is_the_whole_disk_and_n_the_nth_mbr_entry() {
    let (mut st, mut p) = machine();
    let w = st.open(&mut p, b"scsi(0)disk(1)rdisk(0)partition(0)", 0).unwrap();
    let mut mbr = [0u8; 512];
    st.read(&mut p, w, &mut mbr).unwrap();
    assert_eq!(&mbr[510..], &[0x55, 0xaa]);
    let p1 = st.open(&mut p, b"scsi(0)disk(1)rdisk(0)partition(1)", 0).unwrap();
    st.read(&mut p, p1, &mut mbr).unwrap();
    assert_eq!(&mbr[510..], &[0x55, 0xaa], "a FAT boot sector");
    assert_eq!(st.open(&mut p, b"scsi(0)disk(1)rdisk(0)partition(3)", 0).err(), Some(ENOENT));
    let i = st.info(p1).unwrap();
    assert_eq!((i.start, i.typ), (64 * 512, DISK_PERIPHERAL));
}

#[test]
fn a_raw_partition_can_be_written_and_a_file_cannot() {
    let (mut st, mut p) = machine();
    let r = st.open(&mut p, b"scsi(0)disk(1)rdisk(0)partition(2)", 2).unwrap();
    assert_eq!(st.write(&mut p, r, &[7; 22]).unwrap(), 22);
    assert_eq!(st.open(&mut p, LOADER, 1).err(), Some(EROFS));
}

#[test]
fn setupldr_comes_off_the_cd_through_cdrom_fdisk() {
    let (mut st, mut p) = machine();
    let img = st.load(&mut p, b"scsi(0)cdrom(4)fdisk(0)\\mips\\setupldr").unwrap();
    assert_eq!(img.entry, 0x8060_0010);
    let raw = st.open(&mut p, b"scsi(0)cdrom(4)fdisk(0)partition(0)", 0).unwrap();
    let mut b = [0u8; 2048];
    assert_eq!(st.read(&mut p, raw, &mut b).unwrap(), 2048);
    assert_eq!(st.info(raw).unwrap().typ, FLOPPY_PERIPHERAL);
}

#[test]
fn the_console_is_open_as_ids_0_and_1_and_a_second_open_returns_them() {
    let (mut st, mut p) = machine();
    assert_eq!(st.open(&mut p, b"multi(0)key(0)keyboard(0)console(0)", 0), Ok(0));
    assert_eq!(st.open(&mut p, b"multi(0)video(0)monitor(0)console(0)", 1), Ok(1));
    assert_eq!(st.open(&mut p, b"serial(0)", 1), Ok(1));
    assert_eq!(st.close(0), ESUCCESS);
    assert_eq!(st.write(&mut p, 1, b"a\x9b2Jb").unwrap(), 5);
    assert_eq!(p.out, b"a\x1b[2Jb", "8-bit CSI goes out as ESC [");
}

#[test]
fn keys_arrive_as_8_bit_csi_and_a_lone_escape_stays_an_escape() {
    let (mut st, mut p) = machine();
    assert_eq!(st.read_status(&mut p, 0), EAGAIN);
    p.input.extend(*b"q\x1b[Ax\x1b");
    assert_eq!(st.read_status(&mut p, 0), ESUCCESS);
    let mut b = [0u8; 8];
    let n = st.read(&mut p, 0, &mut b).unwrap();
    assert_eq!(&b[..n], b"q\x9bAx\x1b");
    p.input.extend(*b"\x1bOP");
    let n = st.read(&mut p, 0, &mut b).unwrap();
    assert_eq!(&b[..n], b"\x9bOP");
}

#[test]
fn first_boot_finds_the_nt_layout_and_keeps_it_in_the_store() {
    let (mut st, mut p) = machine();
    st.env.set(b"OSLOADER", b"sash");
    assert!(st.derive_boot(&mut p, &mut Volatile));
    assert_eq!(st.env.get(b"osloader"), Some(LOADER));
    assert_eq!(st.env.get(b"SystemPartition"), Some(&b"scsi(0)disk(1)rdisk(0)partition(1)"[..]));
    assert_eq!(st.env.get(b"OSLOADPARTITION"), Some(&b"scsi(0)disk(1)rdisk(0)partition(2)"[..]));
    assert_eq!(st.env.get(b"OSLOADFILENAME"), Some(&b"\\WINNT"[..]));
    // once the variables are NT paths nothing is derived again
    st.env.set(b"OSLOADFILENAME", b"\\X");
    assert!(!st.derive_boot(&mut p, &mut Volatile));
    assert_eq!(st.env.get(b"OSLOADFILENAME"), Some(&b"\\X"[..]));
}

/// `convert D: /fs:ntfs`, or Setup's own choice of NTFS: osloader reads the volume itself, so the firmware only has to name the partition.
#[test]
fn first_boot_takes_an_ntfs_volume_when_no_fat_volume_holds_nt() {
    let sys = mkfat(16, 5000, 2, false, &[("\\os\\winnt40\\osloader.exe", &program())]);
    let mut ntfs = std::vec![0u8; 5000 * 512];
    ntfs[3..11].copy_from_slice(b"NTFS    ");
    ntfs[510..512].copy_from_slice(b"\x55\xaa");
    let (mut st, mut p) = machine_on(mkdisk(&[&sys, &ntfs]), mkiso(&[]));
    assert!(st.derive_boot(&mut p, &mut Volatile));
    assert_eq!(st.env.get(b"OSLOADER"), Some(LOADER));
    assert_eq!(st.env.get(b"OSLOADPARTITION"), Some(&b"scsi(0)disk(1)rdisk(0)partition(2)"[..]));
    assert_eq!(st.env.get(b"OSLOADFILENAME"), Some(&b"\\WINNT"[..]));
    // an empty data volume is no NT system
    let (mut st, mut p) = machine_on(mkdisk(&[&sys, &mkfat(16, 5000, 2, false, &[])]), mkiso(&[]));
    assert!(!st.derive_boot(&mut p, &mut Volatile));
}

/// A store that records what it is asked to keep.
#[derive(Default)]
struct Kept(Vec<(Vec<u8>, Vec<u8>)>);
impl crate::env::Store for Kept {
    fn load(&mut self, _: &mut crate::env::Env) {}
    fn save(&mut self, _: &crate::env::Env, name: &[u8], value: &[u8]) -> bool {
        self.0.push((name.to_vec(), value.to_vec()));
        true
    }
}

/// The Timekeeper NVRAM as memory.
struct Sgi(Vec<u8>);
impl crate::env::ByteMem for Sgi {
    fn rd(&mut self, off: u32) -> u8 {
        self.0[off as usize]
    }
    fn wr(&mut self, off: u32, v: u8) {
        self.0[off as usize] = v;
    }
}

/// Two NT boots on one store: the first derives NT's variables, the second derives them again or finds them stored.
fn nt_boots_twice(store: &mut dyn crate::env::Store) {
    let (mut st, mut p) = machine();
    for boot in 0..2 {
        st.env.clear();
        store.load(&mut st.env);
        st.derive_boot(&mut p, store);
        assert_eq!(st.env.get(b"OSLOADER"), Some(LOADER), "boot {boot}");
        assert_eq!(st.env.get(b"AutoLoad"), Some(&b"Yes"[..]), "NT's route boots itself, boot {boot}");
    }
}

#[test]
fn a_stored_autoload_no_survives_an_nt_boot() {
    use crate::env::{Env, Ip27Nvram, NvAndPage, NvBlock, Store};
    let table = || {
        let mut nv = Ip27Nvram { m: Sgi(std::vec![0; 0x8000]) };
        nv.reinit();
        assert!(nv.save(&Env::new(), b"AutoLoad", b"No"));
        nv
    };
    // the Origin 200's store is SGI's table; the Origin 300 family's is the table and a RAM page
    let mut ip27 = table();
    nt_boots_twice(&mut ip27);
    assert_eq!(ip27.m.0[0x3a5], b'N');

    let mut page = [0u8; 4096];
    let mut ip35 = NvAndPage { nv: table(), page: NvBlock { page: &mut page } };
    nt_boots_twice(&mut ip35);
    assert_eq!(ip35.nv.m.0[0x3a5], b'N');
}

#[test]
fn irix_boot_paths_survive_an_nt_boot() {
    use crate::env::tests::Flash512;
    use crate::env::{Env, IRIX_BOOT_ROWS, Ip27Nvram, NtApart, O2Env, Store};
    let mut ip27 = Ip27Nvram { m: Sgi(std::vec![0; 0x8000]) };
    ip27.reinit();
    let before = ip27.m.0.clone();
    let (mut st, mut p) = machine();
    ip27.load(&mut st.env);
    assert!(st.derive_boot(&mut p, &mut ip27));
    assert_eq!(st.env.get(b"OSLOADER"), Some(LOADER));
    assert!(ip27.m.0 == before, "the Origin 200's table");

    // the O2 has room for both, so NT's are found again on the second boot
    let mut flash = O2Env { f: Flash512(std::vec![0xff; 0x80000], std::vec![]) };
    flash.load(&mut Env::new());
    for name in IRIX_BOOT_ROWS {
        assert!(flash.save(&Env::new(), name.as_bytes(), b"dksc(0,1,8)"));
    }
    let mut o2 = NtApart(flash);
    nt_boots_twice(&mut o2);
    let mut nt = Env::new();
    o2.load(&mut nt);
    assert_eq!(nt.get(b"OSLoader"), Some(LOADER));
    let mut prom = Env::new();
    o2.0.load(&mut prom);
    for name in IRIX_BOOT_ROWS {
        assert_eq!(prom.get(name.as_bytes()), Some(&b"dksc(0,1,8)"[..]), "{name}");
    }
}

#[test]
fn with_no_nt_system_setup_runs_from_the_cd_and_only_the_system_partition_is_stored() {
    let blank = mkfat(12, 200, 1, false, &[]);
    let (mut st, mut p) = machine_on(mkdisk(&[&blank]), mkiso(&[("\\mips\\setupldr", &program())]));
    st.env.set(b"OSLOADER", b"sash");
    st.env.set(b"SYSTEMPARTITION", b"dksc(0,1,8)");
    assert!(!st.derive_boot(&mut p, &mut Volatile));
    let mut kept = Kept::default();
    assert!(st.derive_setup(&mut p, &mut kept));
    assert_eq!(kept.0, [(b"SYSTEMPARTITION".to_vec(), b"scsi(0)disk(1)rdisk(0)partition(1)".to_vec())]);
    assert_eq!(st.env.get(b"OSLOADER"), Some(&b"scsi(0)cdrom(4)fdisk(0)\\mips\\setupldr"[..]));
    assert_eq!(st.env.get(b"SYSTEMPARTITION"), Some(&b"scsi(0)disk(1)rdisk(0)partition(1)"[..]));
    assert_eq!(st.env.get(b"AutoLoad"), Some(&b"Yes"[..]));
    st.open(&mut p, st.env.get(b"OSLOADER").unwrap().to_vec().as_slice(), 0).unwrap();
}

#[test]
fn setup_replaces_a_seeded_nt_loader_that_no_disk_holds() {
    let blank = mkfat(12, 200, 1, false, &[]);
    let (mut st, mut p) = machine_on(mkdisk(&[&blank]), mkiso(&[("\\mips\\setupldr", &program())]));
    st.env.set(b"OSLOADER", LOADER);
    st.env.set(b"SYSTEMPARTITION", b"scsi(0)disk(1)rdisk(0)partition(1)");
    assert!(!st.derive_boot(&mut p, &mut Volatile), "both variables are already ARC paths");
    assert!(st.derive_setup(&mut p, &mut Volatile));
    assert_eq!(st.env.get(b"OSLOADER"), Some(&b"scsi(0)cdrom(4)fdisk(0)\\mips\\setupldr"[..]));
    // a seeded loader that is on the disk is left alone
    let (mut st, mut p) = machine();
    st.env.set(b"OSLOADER", LOADER);
    st.env.set(b"SYSTEMPARTITION", b"scsi(0)disk(1)rdisk(0)partition(1)");
    assert!(!st.derive_setup(&mut p, &mut Volatile));
    assert_eq!(st.env.get(b"OSLOADER"), Some(LOADER));
}

#[test]
fn setup_leaves_an_installed_system_whose_loader_variable_keeps_an_older_alternative() {
    let (mut st, mut p) = machine();
    st.env.set(b"OSLOADER", b"scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe;sash");
    st.env.set(b"SYSTEMPARTITION", b"scsi(0)disk(1)rdisk(0)partition(1)");
    assert!(!st.derive_setup(&mut p, &mut Volatile));
    assert_eq!(st.env.first(b"OSLOADER"), Some(LOADER));
}

#[test]
fn setup_does_not_start_over_an_installed_system_or_without_its_loader() {
    let (mut st, mut p) = machine();
    st.env.set(b"OSLOADER", b"sash");
    assert!(st.derive_boot(&mut p, &mut Volatile));
    assert!(!st.derive_setup(&mut p, &mut Volatile), "the NT layout is already set up to boot");
    let blank = mkfat(12, 200, 1, false, &[]);
    let (mut st, mut p) = machine_on(mkdisk(&[&blank]), mkiso(&[("\\mips\\other", &program())]));
    st.env.set(b"OSLOADER", b"sash");
    assert!(!st.derive_setup(&mut p, &mut Volatile), "a CD without \\mips\\setupldr");
    assert_eq!(st.env.get(b"OSLOADER"), Some(&b"sash"[..]));
}

#[test]
fn a_disk_with_no_partition_runs_arcinst_from_the_cd_before_setup() {
    let cd = mkiso(&[("\\mips\\setupldr", &program()), ("\\mips\\arcinst.exe", &program())]);
    let (mut st, mut p) = machine_on(std::vec![0u8; 64 * 512], cd.clone());
    let mut path = crate::stage::Buf::<160>::new();
    assert!(st.arcinst_for_blank_disk(&mut p, &mut path));
    assert_eq!(path.as_bytes(), b"scsi(0)cdrom(4)fdisk(0)\\mips\\arcinst.exe");
    st.open(&mut p, path.as_bytes(), 0).unwrap();
    // a disk with a partition is left to Setup, whatever is in it; so is a CD without ARCINST
    let part = mkfat(12, 200, 1, false, &[]);
    let (mut st, mut p) = machine_on(mkdisk(&[&part]), cd);
    assert!(!st.arcinst_for_blank_disk(&mut p, &mut path));
    let (mut st, mut p) = machine_on(std::vec![0u8; 64 * 512], mkiso(&[("\\mips\\setupldr", &program())]));
    assert!(!st.arcinst_for_blank_disk(&mut p, &mut path));
}

#[test]
fn a_volume_arcinst_laid_out_is_mounted_afresh() {
    let blank = mkfat(12, 200, 1, false, &[]);
    let (mut st, mut p) = machine_on(mkdisk(&[&blank]), mkiso(&[("\\mips\\setupldr", &program())]));
    st.open(&mut p, b"scsi(0)disk(1)rdisk(0)partition(1)\\x", 0).unwrap_err();
    assert!(st.fat_mounted());
    st.forget_volumes();
    assert!(!st.fat_mounted());
}

#[test]
fn argv_names_the_program_then_the_seven_variables() {
    let (mut st, mut p) = machine();
    st.env.set(b"OSLOADER", b"sash");
    st.derive_boot(&mut p, &mut Volatile);
    st.runtime_defaults("multi(0)key(0)keyboard(0)console(0)", "multi(0)video(0)monitor(0)console(0)");
    let (argc, argv, envp) = st.build_args(LOADER);
    assert_eq!(argc, 8);
    assert_ne!(argv, 0);
    assert_ne!(envp, 0);
    assert!(st.env.get(b"LASTKNOWNGOOD").is_some());
}

#[test]
fn a_variable_setup_extended_boots_its_first_alternative() {
    let (mut st, _) = machine();
    st.env.set(b"OSLOADER", b"scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe;sash");
    st.env.set(b"OSLOADFILENAME", b"\\WINNT;unix");
    st.env.set(b"SYSTEMPARTITION", b"scsi(0)disk(1)rdisk(0)partition(1);dksc(0,1,8)");
    assert_eq!(st.env.first(b"osloader"), Some(LOADER));
    st.runtime_defaults("multi(0)key(0)keyboard(0)console(0)", "multi(0)video(0)monitor(0)console(0)");
    assert_eq!(st.env.get(b"FWSEARCHPATH"), Some(&b"scsi(0)disk(1)rdisk(0)partition(1)"[..]));
    assert_eq!(st.env.first(b"OSLOADFILENAME"), Some(&b"\\WINNT"[..]));
}

#[test]
fn the_time_comes_from_the_clock_and_milliseconds_from_the_stage() {
    let (mut st, mut p) = machine();
    let t = *st.time_fields(&mut p);
    assert_eq!(&t[..6], &[2026, 11, 24, 1, 2, 3]);
    assert_eq!(st.relative_time(&mut p), 0);
}

#[test]
fn the_config_tree_and_memory_list_are_reachable_by_address() {
    let (st, _) = machine();
    let root = st.tree.child(0);
    assert_eq!(st.tree.identifier(st.tree.index(root).unwrap()), "SGI-IP27");
    let first = st.mem.next(0);
    assert_ne!(first, 0);
    assert_eq!(st.mem.list()[0].typ, EXCEPTION_BLOCK);
}

#[test]
fn the_layouts_ram_cap_limits_the_memory_list() {
    let end = |l: Layout| {
        let mut st = Stage::new(l);
        st.link(0x8000_4000);
        let d = *st.mem.list().last().unwrap();
        d.base + d.pages
    };
    let big = |cap| Layout { ram_pages: 0x10_0000, ram_cap_pages: cap, ..layout() };
    assert_eq!(end(big(crate::memdesc::RAM_CAP_PAGES)), crate::memdesc::RAM_CAP_PAGES);
    assert_eq!(end(big(crate::memdesc::KSEG0_CAP_PAGES)), crate::memdesc::KSEG0_CAP_PAGES);
}

#[test]
fn a_region_kept_by_the_layout_goes_in_its_sorted_place_and_the_memory_list_keeps_it_out_of_free_memory() {
    let mut l = Layout { fixed: [(0, 1, EXCEPTION_BLOCK), (1, 2, SYSTEM_PARAMETER_BLOCK), (2, 0x60, FIRMWARE_TEMPORARY), (0x700, 0x710, FIRMWARE_PERMANENT), (0, 0, 0), (0, 0, 0), (0, 0, 0), (0, 0, 0)], nfixed: 4, ..layout() };
    assert!(l.keep((0x300, 0x400, FIRMWARE_PERMANENT)));
    assert!(l.keep((0x7f0, 0x800, FIRMWARE_PERMANENT)));
    assert_eq!(l.fixed[..l.nfixed].iter().map(|r| r.0).collect::<Vec<_>>(), [0, 1, 2, 0x300, 0x700, 0x7f0]);
    let mut st = Stage::new(l);
    st.link(0x8000_4000);
    let kept: Vec<_> = st.mem.list().iter().filter(|d| d.typ == FIRMWARE_PERMANENT).map(|d| (d.base, d.base + d.pages)).collect();
    assert_eq!(kept, [(0x300, 0x400), (0x700, 0x710), (0x7f0, 0x800)]);
}

#[test]
fn the_layout_refuses_a_region_that_overlaps_is_empty_is_past_the_ram_or_does_not_fit() {
    let full = || Layout { fixed: [(0, 1, EXCEPTION_BLOCK), (1, 2, SYSTEM_PARAMETER_BLOCK), (2, 0x60, FIRMWARE_TEMPORARY), (0x700, 0x710, FIRMWARE_PERMANENT), (0, 0, 0), (0, 0, 0), (0, 0, 0), (0, 0, 0)], nfixed: 4, ..layout() };
    for region in [(0x5f, 0x70, 6), (0x70f, 0x720, 6), (0x6f0, 0x701, 6), (0x300, 0x300, 6), (0x7f0, RAM_PAGES + 1, 6)] {
        let mut l = full();
        assert!(!l.keep(region), "{region:?}");
        assert_eq!(l.nfixed, 4);
        assert_eq!(l.fixed[3], (0x700, 0x710, FIRMWARE_PERMANENT));
    }
    // the table holds eight regions
    let mut l = full();
    for i in 0..4 {
        assert!(l.keep((0x100 + 0x10 * i, 0x108 + 0x10 * i, FIRMWARE_PERMANENT)));
    }
    assert!(!l.keep((0x400, 0x408, FIRMWARE_PERMANENT)));
}

#[test]
fn the_stage_lists_the_ram_of_every_node_it_was_given() {
    let mut st = Stage::new(Layout { extra: (1 << 20, 0x4000), ..layout() });
    st.more_ram = [(2 << 20, 0x4000), (3 << 20, 0x2000)];
    st.link(0x8000_4000);
    let tail: Vec<(u32, u32, u32)> = st.mem.list().iter().rev().take(3).map(|d| (d.typ, d.base, d.pages)).collect();
    assert_eq!(tail, [(2, 3 << 20, 0x2000), (2, 2 << 20, 0x4000), (2, 1 << 20, 0x4000)]);
}

fn _unused(_: &mut dyn Disk, _: &mut dyn Platform) {}


fn mbr_image(bytes: usize, parts: &[(u32, u32)], loaded: u32) -> &'static mut [u8] {
    let mut v = std::vec![0u8; bytes];
    for (i, (start, len)) in parts.iter().enumerate() {
        let e = 446 + 16 * i;
        v[e + 4] = 6;
        v[e + 8..e + 12].copy_from_slice(&start.to_le_bytes());
        v[e + 12..e + 16].copy_from_slice(&len.to_le_bytes());
    }
    v[0x1b0..0x1b4].copy_from_slice(&loaded.to_le_bytes());
    v[510] = 0x55;
    v[511] = 0xaa;
    std::boxed::Box::leak(v.into_boxed_slice())
}

#[test]
fn a_ram_disk_ends_with_its_last_partition_or_the_loaded_size() {
    let d = RamDisk::probe(mbr_image(1 << 20, &[(32, 100), (200, 300)], 0)).unwrap();
    assert_eq!(d.len(), 500 * 512);
    let d = RamDisk::probe(mbr_image(1 << 20, &[(32, 100), (200, 300)], 300 * 512)).unwrap();
    assert_eq!(d.len(), 300 * 512, "a disk bigger than RAM is loaded in part");
    assert!(RamDisk::probe(std::boxed::Box::leak(std::vec![0u8; 4096].into_boxed_slice())).is_none());
}

#[test]
fn a_ram_disk_reads_and_writes_its_sectors_and_stops_at_its_end() {
    let mut d = RamDisk::probe(mbr_image(1 << 20, &[(1, 7)], 0)).unwrap();
    assert_eq!(d.sectors(), 8);
    d.write(3, &[7u8; 1024]).unwrap();
    let mut b = [0u8; 512];
    d.read(4, &mut b).unwrap();
    assert_eq!(b, [7u8; 512]);
    assert_eq!(d.read(7, &mut [0u8; 1024]), Err(EIO));
}

#[test]
fn osmode_irix_asks_for_irix_in_any_case_and_nt_or_nothing_does_not() {
    let (mut st, _) = machine();
    assert!(!st.wants_irix());
    for (v, want) in [(&b"irix"[..], true), (b"IRIX", true), (b"nt", false), (b"", false), (b"irix2", false)] {
        st.env.set(b"osmode", v);
        assert_eq!(st.wants_irix(), want, "{:?}", core::str::from_utf8(v));
    }
}

mod devsvc;

// ---- the firmware pages of a PROM's own memory list

fn prom(list: &[(u32, u32, u32)]) -> Vec<crate::memdesc::Desc> {
    list.iter().map(|&(typ, base, pages)| crate::memdesc::Desc { typ, base, pages }).collect()
}

fn runs(list: &[(u32, u32, u32)], own: (u32, u32)) -> Vec<(u32, u32)> {
    let mut out = vec![];
    crate::memdesc::firmware_runs(prom(list), own, |lo, hi| out.push((lo, hi)));
    out
}

#[test]
fn the_o2_proms_firmware_pages_and_the_layers_own_make_one_run() {
    // exception, parameter block, free, then the PROM's low temporary, permanent and high temporary pages, and free again
    let list = [(0, 0, 1), (1, 1, 1), (3, 2, 0xd4e), (6, 0xd50, 0x2b0), (7, 0x1000, 0x100), (6, 0x1100, 0x300), (3, 0x1400, 0xec00)];
    assert_eq!(runs(&list, (0x1400, 0x1700)), [(0xd50, 0x1700)]);
}

#[test]
fn the_runs_follow_the_proms_list_not_a_fixed_range() {
    let list = [(3, 2, 0x1000), (7, 0x1002, 0x10), (3, 0x1012, 0x2000), (6, 0x3012, 0x20)];
    assert_eq!(runs(&list, (0x4000, 0x4100)), [(0x1002, 0x1012), (0x3012, 0x3032), (0x4000, 0x4100)]);
}

#[test]
fn only_firmware_nodes_of_the_proms_list_are_kept() {
    // free, bad, loaded program and the two lists' exception and parameter blocks are not the PROM's pages
    let list = [(0, 0, 1), (1, 1, 1), (2, 2, 4), (3, 6, 4), (4, 10, 4), (5, 14, 4)];
    assert_eq!(runs(&list, (0x1400, 0x1700)), [(0x1400, 0x1700)]);
}

#[test]
fn the_restart_dialog_prints_its_line_and_waits_for_a_key() {
    let mut out = Vec::new();
    let mut polls = 0;
    crate::stage::restart_dialog(|b| out.push(b), || {
        polls += 1;
        (polls == 4).then_some(b' ')
    });
    assert_eq!(out, crate::stage::OKAY_TO_POWER_OFF);
    assert_eq!(polls, 4);
}
