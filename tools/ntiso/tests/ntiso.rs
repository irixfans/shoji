//! Host tests on a synthetic CD: a few made-up files with the shapes of the NT CD's (a MIPS directory, a TXTSETUP.SIF, a kernel with a version resource).
//! Nothing of Microsoft's is here.
use ntiso::iso::{self, Data, Iso, Kind, Node};
use ntiso::{oem, sif, vh};
use std::path::{Path, PathBuf};

const SIF: &str = "[SourceDisksFiles.mips]\r\nold.sys = 1,,,,,,_x,4,1\r\ni8042prt.sys = 1,,,,,,_x,4,1\r\n\r\n[Map.Keyboard]\r\nSTANDARD = PCAT_ENHANCED\r\n\r\n[Map.Mouse]\r\nps2      = \"PS2 MOUSE\"\r\n\r\n[Map.Display]\r\ng364     = *G364\r\ns3       = *S3\r\n\r\n[Display.Load]\r\ng364     = jazzg364.sys\r\n\r\n[Extenders.Load]\r\n;\r\npcmcia = pcmcia.sys,4\r\n\r\n[Display]\r\ng364     = \"Frame Buffer 364\",files.video\r\n\r\n[Mouse]\r\nps2 = \"Mouse Port Mouse\",files.i8042,i8042prt\r\n\r\n[Keyboard]\r\nSTANDARD = \"XT, AT, or Enhanced Keyboard\",files.i8042,i8042prt\r\n\r\n[files.video]\r\njazzg364.sys,4\r\n\x1a";

fn work(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn kernel(v: (u16, u16, u16, u16)) -> Vec<u8> {
    let mut k = vec![0x55u8; 300];
    k.extend([0xbd, 0x04, 0xef, 0xfe, 0, 0, 1, 0]);
    k.extend(((v.0 as u32) << 16 | v.1 as u32).to_le_bytes());
    k.extend(((v.2 as u32) << 16 | v.3 as u32).to_le_bytes());
    k.extend([0u8; 40]);
    k
}

struct Cd {
    files: Vec<(&'static str, Vec<u8>)>,
}

impl Cd {
    fn nt() -> Cd {
        Cd {
            files: vec![
                ("MIPS/SETUPLDR", b"loader".to_vec()),
                ("MIPS/TXTSETUP.SIF", SIF.as_bytes().to_vec()),
                ("MIPS/NTOSKRNL.EXE", kernel((4, 0, 1381, 1))),
                ("MIPS/PRODSPEC.INI", b"[Product]\r\nProduct=Windows NT Workstation\r\n".to_vec()),
                ("MIPS/KBDUS.DLL", b"kbd".to_vec()),
                ("MIPS/I8042PRT.SY_", b"compressed".to_vec()),
                ("MIPS/DRIVERS/SUB.TXT", b"nested".to_vec()),
                ("CDROM_W.40", b"w40".to_vec()),
                ("I386/OTHER.TXT", b"x86 files stay".to_vec()),
            ],
        }
    }

    fn without(mut self, p: &str) -> Cd {
        self.files.retain(|f| f.0 != p);
        self
    }

    fn with(mut self, p: &'static str, d: Vec<u8>) -> Cd {
        self.files.retain(|f| f.0 != p);
        self.files.push((p, d));
        self
    }

    fn write(&self, dir: &Path) -> PathBuf {
        let mut root = Node { name: String::new(), date: [96, 10, 14, 1, 38, 0, 0], kind: Kind::Dir(vec![]) };
        for (p, d) in &self.files {
            root.insert(p, d.clone()).unwrap();
        }
        let path = dir.join("nt.iso");
        iso::write(&path, &root, &iso::new_pvd("NTWKS40A"), None).unwrap();
        path
    }
}

/// A drivers directory with an empty file for every build the machine's answer set names.
fn fake_drivers(dir: &Path, machine: &str) -> PathBuf {
    let (_, set, port, _) = *ntiso::MACHINES.iter().find(|m| m.0 == machine).unwrap();
    let files = ntiso::embedded::answer_set(set);
    let manifest: toml::Table = toml::from_str(&sif::latin1(&files["manifest.toml"])).unwrap();
    let d = dir.join(format!("drivers-{machine}"));
    std::fs::create_dir_all(d.join("hals")).unwrap();
    std::fs::create_dir_all(d.join("drivers")).unwrap();
    for n in oem::needed_builds(&manifest, &oem::entries_of(&manifest)) {
        let p = if n == "hal" { d.join("hals").join(format!("{port}.dll")) } else { d.join("drivers").join(&n) };
        std::fs::write(p, format!("fake {n}")).unwrap();
    }
    d
}

fn args(list: &[&str]) -> ntiso::Args {
    ntiso::parse(&list.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
}

/// A CD for the prepared disk (unattended text mode), which is what a `--disk` build makes.
fn build(dir: &Path, machine: &str, cd: &Path, extra: &[&str]) -> Result<PathBuf, String> {
    let disk = dir.join(format!("{machine}.disk"));
    let mut v = extra.to_vec();
    if !v.contains(&"--disk") {
        v.extend(["--disk", disk.to_str().unwrap()]);
    }
    build_blank(dir, machine, cd, &v)
}

/// A CD for a blank disk: no `--disk`, so Setup is answered at the keyboard.
fn build_blank(dir: &Path, machine: &str, cd: &Path, extra: &[&str]) -> Result<PathBuf, String> {
    let drivers = fake_drivers(dir, machine);
    let out = dir.join(format!("{machine}.iso"));
    let mut v = vec![machine, "--nt-iso", cd.to_str().unwrap(), "--drivers", drivers.to_str().unwrap(), "-o", out.to_str().unwrap(), "--force"];
    v.extend(extra);
    ntiso::run(&args(&v))?;
    Ok(out)
}

fn read(iso_path: &Path, path: &str) -> Vec<u8> {
    let mut i = Iso::open(iso_path).unwrap();
    match i.root.find(path).unwrap_or_else(|| panic!("{path} is not on the CD")).kind.clone() {
        Kind::File(Data::Iso { lba, size }) => i.read_file(lba, size).unwrap(),
        _ => panic!("{path} is not a file"),
    }
}

#[test]
fn an_image_reads_back_as_written_with_nested_directories_and_shared_data() {
    let dir = work("roundtrip");
    let cd = Cd::nt().write(&dir);
    let mut i = Iso::open(&cd).unwrap();
    assert_eq!(&i.pvd[40..48], b"NTWKS40A");
    let mut names: Vec<String> = i.root.files().into_iter().map(|f| f.0).collect();
    names.sort();
    assert_eq!(names, ["CDROM_W.40", "I386/OTHER.TXT", "MIPS/DRIVERS/SUB.TXT", "MIPS/I8042PRT.SY_", "MIPS/KBDUS.DLL", "MIPS/NTOSKRNL.EXE", "MIPS/PRODSPEC.INI", "MIPS/SETUPLDR", "MIPS/TXTSETUP.SIF"]);
    assert_eq!(read(&cd, "mips/drivers/sub.txt"), b"nested");
    // a copy of the image keeps data two names share stored once
    let out = dir.join("copy.iso");
    let mut root = i.root.clone();
    if let Kind::Dir(k) = &mut root.kind {
        let first = k.iter().find(|n| n.name == "CDROM_W.40").unwrap().clone();
        k.push(Node { name: "SAME.40".into(), ..first });
    }
    let pvd = i.pvd;
    iso::write(&out, &root, &pvd, Some(&mut i)).unwrap();
    assert_eq!(read(&out, "SAME.40"), b"w40");
    assert_eq!(std::fs::metadata(&out).unwrap().len(), std::fs::metadata(&cd).unwrap().len());
}

#[test]
fn directory_records_are_in_iso_order_and_never_cross_a_sector() {
    let dir = work("order");
    let mut root = Node { name: String::new(), date: [0; 7], kind: Kind::Dir(vec![]) };
    for n in 0..300 {
        root.insert(&format!("F{n:03}.DAT"), vec![n as u8; 3]).unwrap();
    }
    root.insert("A.B", vec![1]).unwrap();
    root.insert("A-B.C", vec![2]).unwrap();
    root.insert("AB", vec![3]).unwrap();
    let p = dir.join("many.iso");
    iso::write(&p, &root, &iso::new_pvd("MANY"), None).unwrap();
    let raw = std::fs::read(&p).unwrap();
    let pvd = &raw[16 * 2048..17 * 2048];
    let (lba, size) = (u32::from_le_bytes(pvd[158..162].try_into().unwrap()) as usize, u32::from_le_bytes(pvd[166..170].try_into().unwrap()) as usize);
    let d = &raw[lba * 2048..lba * 2048 + size];
    let mut ids = vec![];
    for s in d.chunks(2048) {
        let mut at = 0;
        while at < 2048 && s[at] != 0 {
            let len = s[at] as usize;
            assert!(at + len <= 2048);
            ids.push(String::from_utf8_lossy(&s[at + 33..at + 33 + s[at + 32] as usize]).into_owned());
            at += len;
        }
    }
    // "." and ".." first; then a name sorts by its name part, space padded, before its extension
    assert_eq!(&ids[2..6], ["A.B", "A-B.C", "AB", "F000.DAT"]);
    let mut i = Iso::open(&p).unwrap();
    assert_eq!(i.root.files().len(), 303);
    let Some(Kind::File(Data::Iso { lba, size })) = i.root.find("F299.DAT").map(|n| n.kind.clone()) else { panic!() };
    assert_eq!(i.read_file(lba, size).unwrap(), vec![299u32 as u8; 3]);
}

#[test]
fn a_file_that_is_not_an_iso_is_refused() {
    let dir = work("notiso");
    let p = dir.join("x.iso");
    std::fs::write(&p, vec![0u8; 40000]).unwrap();
    assert!(Iso::open(&p).is_err());
    std::fs::write(&p, b"short").unwrap();
    assert!(Iso::open(&p).is_err());
}

#[test]
fn the_final_release_is_taken_without_a_build_warning() {
    let dir = work("final");
    let mut i = Iso::open(&Cd::nt().write(&dir)).unwrap();
    let info = ntiso::inspect(&mut i).unwrap();
    assert_eq!(info.version, Some(ntiso::FINAL));
    assert_eq!(info.product, "Windows NT Workstation");
    assert!(!info.warnings.iter().any(|w| w.contains("kernel") || w.contains("Workstation")), "{:?}", info.warnings);
}

#[test]
fn another_build_or_product_warns_and_is_not_refused() {
    let dir = work("other");
    let cd = Cd::nt().with("MIPS/NTOSKRNL.EXE", kernel((4, 0, 1381, 0))).with("MIPS/PRODSPEC.INI", b"Product=Windows NT Server\r\n".to_vec()).write(&dir);
    let w = ntiso::inspect(&mut Iso::open(&cd).unwrap()).unwrap().warnings;
    assert!(w.iter().any(|w| w.contains("4.0.1381.0") && w.contains("not the final")), "{w:?}");
    assert!(w.iter().any(|w| w.contains("Windows NT Server")), "{w:?}");
    build(&dir, "origin300", &cd, &[]).expect("a warning is not a refusal");
    let cd = Cd::nt().with("MIPS/NTOSKRNL.EXE", vec![1; 64]).write(&dir);
    assert!(ntiso::inspect(&mut Iso::open(&cd).unwrap()).unwrap().warnings.iter().any(|w| w.contains("no version")));
}

#[test]
fn a_cd_that_is_not_nt_for_mips_is_refused_and_named() {
    let dir = work("notnt");
    let cd = Cd::nt().without("MIPS/SETUPLDR").without("CDROM_W.40").write(&dir);
    let e = build(&dir, "o2", &cd, &[]).unwrap_err();
    assert!(e.contains("MIPS/SETUPLDR") && e.contains("CDROM_W.40"), "{e}");
}

#[test]
fn every_machine_builds_a_cd_that_is_the_users_plus_the_manifest() {
    let dir = work("machines");
    let cd = Cd::nt().write(&dir);
    let before = ntiso::hash_all(&mut Iso::open(&cd).unwrap()).unwrap();
    for (name, set, port, _) in ntiso::MACHINES {
        let out = build(&dir, name, &cd, &["--manifest", dir.join(format!("{name}.toml")).to_str().unwrap()]).unwrap_or_else(|e| panic!("{name}: {e}"));
        let after = ntiso::hash_all(&mut Iso::open(&out).unwrap()).unwrap();
        for (p, h) in &before {
            if p != "MIPS/TXTSETUP.SIF" {
                assert_eq!(after.get(p), Some(h), "{name}: {p} changed");
            }
        }
        assert!(after.contains_key("MIPS/WINNT.SIF"), "{name}");
        assert!(after.keys().any(|p| p.starts_with("$OEM$/TEXTMODE/") && p.ends_with("TXTSETUP.OEM")), "{name}");
        // the manifest says what was added, each file with its hash
        let m: toml::Table = toml::from_str(&std::fs::read_to_string(dir.join(format!("{name}.toml"))).unwrap()).unwrap();
        for f in m["file"].as_array().unwrap() {
            assert_eq!(after.get(f["dest"].as_str().unwrap()), Some(&f["sha256"].as_str().unwrap().to_string()), "{name} {f}");
        }
        let old = SIF.as_bytes();
        let new = read(&out, "MIPS/TXTSETUP.SIF");
        assert!(sif::added_only(old, &new) && new.len() > old.len(), "{name} {port} {set}");
    }
}

#[test]
fn the_hal_goes_in_text_mode_as_an_oem_file_under_its_own_name() {
    let dir = work("hal");
    let cd = Cd::nt().write(&dir);
    let out = build(&dir, "origin300", &cd, &[]).unwrap();
    assert_eq!(read(&out, "$OEM$/TEXTMODE/SINDOWS.DLL"), b"fake hal");
    assert_eq!(read(&out, "$OEM$/TEXTMODE/SINDOWS.TAG"), b"SGI Windows NT Drivers\r\n");
    let oemsif = String::from_utf8(read(&out, "MIPS/WINNT.SIF")).unwrap();
    assert!(oemsif.contains("OemPreinstall"), "{oemsif}");
}

#[test]
fn the_added_text_mode_lines_are_the_originals_plus_ours_in_the_files_own_line_endings() {
    let dir = work("sif");
    let cd = Cd::nt().write(&dir);
    let out = build(&dir, "origin300", &cd, &[]).unwrap();
    let new = String::from_utf8(read(&out, "MIPS/TXTSETUP.SIF")).unwrap();
    assert!(new.contains("ioc3kbd = SGI-IOC3-KEYB\r\n"), "{new}");
    assert!(!new.replace("\r\n", "").contains('\n'));
    assert!(new.ends_with("\x1a"));
    assert!(sif::added_only(SIF.as_bytes(), new.as_bytes()));
}

#[test]
fn a_set_changes_one_answer_and_a_bad_one_is_refused() {
    let dir = work("set");
    let cd = Cd::nt().write(&dir);
    let out = build(&dir, "o2", &cd, &["--set", "UserData.ComputerName=NT1"]).unwrap();
    let text = String::from_utf8(read(&out, "MIPS/WINNT.SIF")).unwrap();
    let line = text.lines().find(|l| l.trim_start().to_lowercase().starts_with("computername")).unwrap();
    assert!(line.contains("NT1"), "{line}");
    for bad in ["UserData.ComputerName=a;b", "UserData.Nope=1", "Nosuch.ComputerName=x", "ComputerName=x"] {
        let e = build(&dir, "o2", &cd, &["--set", bad]).unwrap_err();
        assert!(e.contains("--set"), "{bad}: {e}");
    }
}

#[test]
fn missing_driver_files_are_all_named_before_anything_is_written() {
    let dir = work("missing");
    let cd = Cd::nt().write(&dir);
    let empty = dir.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let out = dir.join("never.iso");
    let e = ntiso::run(&args(&["origin300", "--nt-iso", cd.to_str().unwrap(), "--drivers", empty.to_str().unwrap(), "-o", out.to_str().unwrap()])).unwrap_err();
    assert!(e.contains("hals/ip35.dll") && e.contains("ioc3kbd.sys"), "{e}");
    assert!(!out.exists());
}

#[test]
fn an_existing_output_is_kept_without_force() {
    let dir = work("force");
    let cd = Cd::nt().write(&dir);
    let out = build(&dir, "o2", &cd, &[]).unwrap();
    let drivers = fake_drivers(&dir, "o2");
    let e = ntiso::run(&args(&["o2", "--nt-iso", cd.to_str().unwrap(), "--drivers", drivers.to_str().unwrap(), "-o", out.to_str().unwrap()])).unwrap_err();
    assert!(e.contains("exists"), "{e}");
}

#[test]
fn a_driver_that_collides_with_a_retail_name_is_refused() {
    let dir = work("collide");
    let cd = Cd::nt().with("MIPS/IOC3KBD.SYS", b"theirs".to_vec()).write(&dir);
    let e = build(&dir, "origin300", &cd, &[]).unwrap_err();
    assert!(e.contains("MIPS/IOC3KBD.SYS"), "{e}");
}

#[test]
fn boot_files_go_to_one_directory_and_are_reported() {
    let dir = work("boot");
    let cd = Cd::nt().write(&dir);
    let bf = dir.join("bootfiles");
    std::fs::create_dir_all(&bf).unwrap();
    std::fs::write(bf.join("flash-ip35.bin"), b"fw").unwrap();
    std::fs::write(bf.join("shim.elf"), b"shim").unwrap();
    std::fs::write(bf.join("layer-ip35.bin"), b"layer").unwrap();
    let disk = dir.join("boot.img");
    let out = build(&dir, "origin300", &cd, &["--boot-files", bf.to_str().unwrap(), "--boot-disk", disk.to_str().unwrap()]).unwrap();
    assert_eq!(read(&out, "SHOJI/IP35.BIN"), b"fw");
    assert_eq!(read(&out, "SHOJI/SHIM.ELF"), b"shim");
    assert_eq!(read(&out, "SHOJI/LAYER35.BIN"), b"layer");
    let img = std::fs::read(&disk).unwrap();
    let names: Vec<String> = vh::entries(&img).unwrap().into_iter().map(|e| e.0).collect();
    assert_eq!(names, ["shim", "nt", "layer"]);
    assert_eq!(img.len(), 4194304);
    // a directory with none of the port's files, and a port with no chain loader
    let empty = dir.join("nobootfiles");
    std::fs::create_dir_all(&empty).unwrap();
    assert!(build(&dir, "origin300", &cd, &["--boot-files", empty.to_str().unwrap()]).unwrap_err().contains("none of"));
    std::fs::write(bf.join("flash-o2.bin"), b"o2").unwrap();
    assert!(build(&dir, "o2", &cd, &["--boot-files", bf.to_str().unwrap(), "--boot-disk", disk.to_str().unwrap()]).unwrap_err().contains("--boot-disk"));
}

#[test]
fn the_disk_has_arcinsts_layout_and_the_local_source_on_d() {
    let dir = work("disk");
    let cd = Cd::nt().write(&dir);
    let disk = dir.join("disk.raw");
    let out = build(&dir, "origin300", &cd, &["--disk", disk.to_str().unwrap()]).unwrap();
    let mut f = std::fs::File::open(&disk).unwrap();
    assert_eq!(f.metadata().unwrap().len(), 2 << 30);
    let mut mbr = [0u8; 512];
    std::io::Read::read_exact(&mut f, &mut mbr).unwrap();
    assert_eq!(&mbr[510..], [0x55, 0xaa]);
    assert_eq!((mbr[450], mbr[466]), (6, 5));
    assert_eq!(u32::from_le_bytes(mbr[454..458].try_into().unwrap()), 32);
    // D: read back by following its FAT chains, and compared with the CD's own bytes
    let d = ntiso::disk::read_d(&disk).unwrap();
    assert_eq!(d["$WIN_NT$.~LS/MIPS/SETUPLDR"], b"loader");
    assert_eq!(d["$WIN_NT$.~LS/MIPS/KBDUS.DLL"], b"kbd");
    assert_eq!(d["$WIN_NT$.~LS/KBDUS.DLL"], b"kbd");
    assert_eq!(d["$WIN_NT$.~LS/MIPS/DRIVERS/SUB.TXT"], b"nested");
    assert_eq!(d["$WIN_NT$.~LS/$OEM$/TEXTMODE/SINDOWS.DLL"], b"fake hal");
    assert_eq!(d["$WIN_NT$.~LS/$OEM$/CMDLINES.TXT"], read(&out, "$OEM$/CMDLINES.TXT"));
    assert_eq!(d["$WIN_NT$.~LS/MIPS/TXTSETUP.SIF"], read(&out, "MIPS/TXTSETUP.SIF"), "the disk holds the extended file");
    assert!(d.keys().all(|k| k.starts_with("$WIN_NT$.~LS/")) && !d.keys().any(|k| k.contains("I386")), "only \\MIPS is the local source");
}

#[test]
fn the_disks_file_systems_pass_fsck_when_it_is_installed() {
    if std::process::Command::new("fsck.fat").arg("--help").output().is_err() {
        eprintln!("no fsck.fat here: skipped");
        return;
    }
    let dir = work("fsck");
    let cd = Cd::nt().write(&dir);
    let disk = dir.join("disk.raw");
    build(&dir, "origin300", &cd, &["--disk", disk.to_str().unwrap()]).unwrap();
    for (name, skip, count) in [("sys", 32u64, 12256u64), ("d", 12320, 4181984)] {
        let part = dir.join(format!("{name}.part"));
        let r = std::process::Command::new("dd").args([&format!("if={}", disk.display()), &format!("of={}", part.display()), "bs=1M", "iflag=skip_bytes,count_bytes", &format!("skip={}", skip * 512), &format!("count={}", count * 512), "conv=sparse", "status=none"]).status().unwrap();
        assert!(r.success());
        let r = std::process::Command::new("fsck.fat").arg("-n").arg(&part).output().unwrap();
        assert!(r.status.success(), "{name}: {}{}", String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&r.stderr));
        std::fs::remove_file(&part).unwrap();
    }
}

#[test]
fn verification_catches_a_changed_microsoft_file_a_stray_file_and_a_missing_manifest_file() {
    let dir = work("verify");
    let cd = Cd::nt().write(&dir);
    let out = build(&dir, "o2", &cd, &[]).unwrap();
    let set = ntiso::embedded::answer_set("ip32/setup");
    let drivers = fake_drivers(&dir, "o2");
    let mut i = Iso::open(&cd).unwrap();
    let before = ntiso::hash_all(&mut i).unwrap();
    let old = SIF.as_bytes().to_vec();
    let sif_cd = Iso::open(&cd).unwrap();
    let cdinfo = oem::Cd::new(sif_cd.root.files().into_iter().map(|f| f.0), SIF.to_string());
    let tree = oem::build(&oem::Options { set: &set, drivers_dir: &drivers, port: "ip32", bench: false, interactive: false }, &cdinfo).unwrap();
    let after = ntiso::hash_all(&mut Iso::open(&out).unwrap()).unwrap();
    let new = read(&out, "MIPS/TXTSETUP.SIF");
    assert!(oem::verify(&tree, &before, &after, &old, &new, &[]).is_empty());
    let mut bad = after.clone();
    bad.insert("MIPS/SETUPLDR".into(), "0".repeat(64));
    bad.insert("STRAY.TXT".into(), "1".repeat(64));
    bad.remove("MIPS/WINNT.SIF");
    let p = oem::verify(&tree, &before, &bad, &old, &new, &[]);
    assert!(p.iter().any(|m| m.contains("SETUPLDR") && m.contains("differs")), "{p:?}");
    assert!(p.iter().any(|m| m.contains("STRAY.TXT")), "{p:?}");
    assert!(p.iter().any(|m| m.contains("WINNT.SIF") && m.contains("missing")), "{p:?}");
    let mut changed = SIF.replace("g364     = *G364", "g364     = *G365").into_bytes();
    changed.extend(b"");
    let p = oem::verify(&tree, &before, &after, &old, &changed, &[]);
    assert!(p.iter().any(|m| m.contains("more than inserted lines")), "{p:?}");
}

#[test]
fn text_mode_lines_go_after_the_last_entry_of_their_section_and_nowhere_else() {
    let add = vec![("Map.Mouse".to_string(), vec!["x = \"y\"".to_string()]), ("Brand.New".to_string(), vec!["k = v".to_string()])];
    let new = sif::extend(SIF, &add).unwrap();
    assert!(new.contains("ps2      = \"PS2 MOUSE\"\r\nx = \"y\"\r\n\r\n[Map.Display]"), "{new}");
    assert!(new.contains("\r\n\r\n[Brand.New]\r\nk = v\r\n\x1a"));
    assert_eq!(sif::extend("[A]\r\n[a]\r\n", &vec![("A".into(), vec!["x".into()])]).unwrap_err(), "[A] appears 2 times in the file");
    assert!(!sif::added_only(b"a\r\nb\r\n", b"a\nb\r\n"));
    assert!(!sif::added_only(b"a\x0cb\r\n", b"a\r\nb\r\n"));
}

#[test]
fn a_map_pattern_the_retail_file_already_matches_is_a_collision() {
    let d: toml::Table = toml::from_str("name = 'x'\nclass = 'display'\nroutes = ['text']\nidentifier = 'S3'\ndescription = 'd'\n").unwrap();
    let bad = sif::retail_collisions(SIF, &[d]);
    assert!(bad.iter().any(|b| b.contains("Map.Display") || b.contains("map.display")), "{bad:?}");
}

#[test]
fn the_volume_header_checks_out() {
    let img = vh::build(&[("shim".into(), vec![7; 700]), ("layer".into(), vec![8; 10])], 8192).unwrap();
    assert_eq!(img.len(), 8192);
    assert!(vh::checksum_ok(&img));
    let e = vh::entries(&img).unwrap();
    assert_eq!(e, [("shim".to_string(), 1, 700), ("layer".to_string(), 3, 10)]);
    assert!(vh::build(&[("toolongname".into(), vec![1])], 0).is_err());
    assert!(vh::build(&[("a".into(), vec![]), ("a".into(), vec![])], 0).is_err());
}

#[test]
fn our_text_mode_lines_agree_with_the_python_tool_for_every_answer_set() {
    // tools/ntsetup/mktxtsetup is what the repository's other checks use; the two must never differ on the same inputs
    let tool = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ntsetup/mktxtsetup");
    if !tool.is_file() || std::process::Command::new("python3").arg("-c").arg("import tomllib").status().map(|s| !s.success()).unwrap_or(true) {
        eprintln!("no python3 with tomllib or no tools/ntsetup here: skipped");
        return;
    }
    let dir = work("python");
    let cd = Cd::nt().write(&dir);
    for (name, ..) in ntiso::MACHINES {
        for blank in [false, true] {
        let out = if blank { build_blank } else { build }(&dir, name, &cd, &["--manifest", dir.join("m.toml").to_str().unwrap()]).unwrap();
        std::fs::write(dir.join("in.sif"), SIF).unwrap();
        let r = std::process::Command::new("python3").arg("-I").arg(&tool).arg(dir.join("in.sif")).arg(dir.join("m.toml")).arg(dir.join("py.sif")).output().unwrap();
        assert!(r.status.success(), "{name}: {}", String::from_utf8_lossy(&r.stderr));
        assert_eq!(std::fs::read(dir.join("py.sif")).unwrap(), read(&out, "MIPS/TXTSETUP.SIF"), "{name} blank={blank}");
        }
    }
}

#[test]
fn a_cd_for_a_blank_disk_names_its_hal_in_txtsetup_sif_and_is_not_unattended() {
    let dir = work("blank");
    let cd = Cd::nt().write(&dir);
    let blank = build_blank(&dir, "o2", &cd, &[]).unwrap();
    let sif = String::from_utf8(read(&blank, "MIPS/TXTSETUP.SIF")).unwrap();
    for want in ["sgi_ip32 = SGI-IP32\r\n", "sgi_ip32 = windo2.dll, ,hal.dll\r\n", "sgi_ip32 = windo2.dll\r\n", "windo2.dll = 1,,,,,,_x,1,3\r\n", "aic78xx = *AIC78XX\r\n"] {
        assert!(sif.contains(want), "{want:?} is not in\n{sif}");
    }
    assert_eq!(read(&blank, "MIPS/WINDO2.DLL"), b"fake hal");
    let answers = String::from_utf8(read(&blank, "MIPS/WINNT.SIF")).unwrap();
    for gone in ["[Unattended]", "MsDosInitiated", "[MassStorageDrivers]", "[DisplayDrivers]"] {
        assert!(!answers.contains(gone), "{gone} is in\n{answers}");
    }
    assert!(answers.contains("[GuiUnattended]") && answers.contains("[UserData]"), "{answers}");
    let prepared = String::from_utf8(read(&build(&dir, "o2", &cd, &[]).unwrap(), "MIPS/TXTSETUP.SIF")).unwrap();
    assert!(!prepared.contains("sgi_ip32"), "the prepared-disk CD takes its HAL from txtsetup.oem: {prepared}");
}
