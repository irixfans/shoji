//! Host tests on a synthetic CD: a few made-up files with the shapes of the NT CD's (a MIPS directory, a TXTSETUP.SIF, a kernel with a version resource).
//! Nothing of Microsoft's is here.
mod common;
use sgimkiso::iso::{self, Data, Iso, Kind, Node};
use sgimkiso::{cdedit, oem, sif, vh};
use std::path::{Path, PathBuf};

const LAYOUT: &str = "[Version]\r\nsignature=\"$Windows NT$\"\r\n\r\n[SourceDisksFiles]\r\nsystem = 1,,188416,,,,,,0\r\n\r\n[SourceDisksFiles.alpha]\r\nhalx.dll = 1,,1000,,,,_x,1,3\r\n\r\n[SourceDisksFiles.mips]\r\nold.sys = 1,,1234,,,,_x,4,1\r\ni8042prt.sys = 1,,1,,,,_x,4,1\r\n\r\n[Strings]\r\nwkscd = \"CD\"\r\n";
const DOSNET: &str = "[Directories]\r\nd1 = MIPS\r\n\r\n[Files]\r\nd1,usetup.exe,system32\\smss.exe\r\n[SpaceRequirements]\r\nBootDrive = 1\r\n\r\n[Files]\r\nd1,old.sys\r\nd1,i8042prt.sys\r\n";
const DISPLAY: &str = "\r\n; Display.inf\r\n[DestinationDirs]\r\njazzg364.Miniport = 12\r\njazzg364.Display = 11\r\n\r\n[Manufacturer]\r\n%Mips% = Mips.Mfg\r\n\r\n[Mips.Mfg]\r\n %Mips% Frame Buffer 364 = jazzg364, JAZZG364_COMPAT\r\n\r\n[jazzg364]\r\nCopyFiles=jazzg364.Miniport, jazzg364.Display\r\n\r\n[Strings]\r\nMips = \"Mips\"\r\nREG_DWORD = 0x00010001\r\n";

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
                ("MIPS/LAYOUT.INF", LAYOUT.as_bytes().to_vec()),
                ("MIPS/DOSNET.INF", DOSNET.as_bytes().to_vec()),
                ("MIPS/SYSTEM", common::template_hive()),
                ("MIPS/DISPLAY.IN_", common::stored_cabinet("display.inf", DISPLAY.as_bytes())),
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

/// A drivers directory with an empty file for every build the family's answer set names.
fn fake_drivers(dir: &Path, machine: &str) -> PathBuf {
    let (port, set, _) = *sgimkiso::FAMILIES.iter().find(|m| m.0 == machine).unwrap();
    let files = sgimkiso::embedded::answer_set(set);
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

fn args(list: &[&str]) -> sgimkiso::Args {
    sgimkiso::parse(&list.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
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
    let mut v = vec!["--machine", machine, "--nt-iso", cd.to_str().unwrap(), "--drivers", drivers.to_str().unwrap(), "-o", out.to_str().unwrap(), "--force"];
    v.extend(extra);
    sgimkiso::run(&args(&v))?;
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
    assert_eq!(names, ["CDROM_W.40", "I386/OTHER.TXT", "MIPS/DISPLAY.IN_", "MIPS/DOSNET.INF", "MIPS/DRIVERS/SUB.TXT", "MIPS/I8042PRT.SY_", "MIPS/KBDUS.DLL", "MIPS/LAYOUT.INF", "MIPS/NTOSKRNL.EXE", "MIPS/PRODSPEC.INI", "MIPS/SETUPLDR", "MIPS/SYSTEM", "MIPS/TXTSETUP.SIF"]);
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
    let info = sgimkiso::inspect(&mut i).unwrap();
    assert_eq!(info.version, Some(sgimkiso::FINAL));
    assert_eq!(info.product, "Windows NT Workstation");
    assert!(!info.warnings.iter().any(|w| w.contains("kernel") || w.contains("Workstation")), "{:?}", info.warnings);
}

#[test]
fn another_build_or_product_warns_and_is_not_refused() {
    let dir = work("other");
    let cd = Cd::nt().with("MIPS/NTOSKRNL.EXE", kernel((4, 0, 1381, 0))).with("MIPS/PRODSPEC.INI", b"Product=Windows NT Server\r\n".to_vec()).write(&dir);
    let w = sgimkiso::inspect(&mut Iso::open(&cd).unwrap()).unwrap().warnings;
    assert!(w.iter().any(|w| w.contains("4.0.1381.0") && w.contains("not the final")), "{w:?}");
    assert!(w.iter().any(|w| w.contains("Windows NT Server")), "{w:?}");
    build(&dir, "ip35", &cd, &[]).expect("a warning is not a refusal");
    let cd = Cd::nt().with("MIPS/NTOSKRNL.EXE", vec![1; 64]).write(&dir);
    assert!(sgimkiso::inspect(&mut Iso::open(&cd).unwrap()).unwrap().warnings.iter().any(|w| w.contains("no version")));
}

#[test]
fn a_cd_that_is_not_nt_for_mips_is_refused_and_named() {
    let dir = work("notnt");
    let cd = Cd::nt().without("MIPS/SETUPLDR").without("CDROM_W.40").write(&dir);
    let e = build(&dir, "ip32", &cd, &[]).unwrap_err();
    assert!(e.contains("MIPS/SETUPLDR") && e.contains("CDROM_W.40"), "{e}");
}

#[test]
fn every_machine_builds_a_cd_that_is_the_users_plus_the_manifest() {
    let dir = work("machines");
    let cd = Cd::nt().write(&dir);
    let before = sgimkiso::hash_all(&mut Iso::open(&cd).unwrap()).unwrap();
    for (name, set, _) in sgimkiso::FAMILIES {
        let port = name;
        let out = build(&dir, name, &cd, &["--manifest", dir.join(format!("{name}.toml")).to_str().unwrap()]).unwrap_or_else(|e| panic!("{name}: {e}"));
        let after = sgimkiso::hash_all(&mut Iso::open(&out).unwrap()).unwrap();
        for (p, h) in &before {
            // the files the CD edits: text files get lines, DISPLAY.IN_ becomes the plain DISPLAY.INF
            if !["MIPS/TXTSETUP.SIF", "MIPS/LAYOUT.INF", "MIPS/DOSNET.INF", "MIPS/SYSTEM", "MIPS/DISPLAY.IN_"].contains(&p.as_str()) {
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
fn a_family_with_one_computer_names_its_hal_as_an_oem_file_and_one_with_a_choice_leaves_it_to_setup() {
    let dir = work("hal");
    let cd = Cd::nt().write(&dir);
    let out = build(&dir, "ip22", &cd, &[]).unwrap();
    assert_eq!(read(&out, "$OEM$/TEXTMODE/WINDY.DLL"), b"fake hal");
    assert_eq!(read(&out, "$OEM$/TEXTMODE/WINDY.TAG"), b"SGI Windows NT Drivers\r\n");
    let answers = String::from_utf8(read(&out, "MIPS/WINNT.SIF")).unwrap();
    assert!(answers.contains("OemPreinstall") && answers.contains("ComputerType = \"SGI Indy and Indigo2 (IP22)\", OEM"), "{answers}");
    // an IP35 CD names no computer: Setup matches the firmware's identifier and takes the HAL from \MIPS
    let out = build(&dir, "ip35", &cd, &[]).unwrap();
    assert_eq!(read(&out, "MIPS/SINDOWS.DLL"), b"fake hal");
    let answers = String::from_utf8(read(&out, "MIPS/WINNT.SIF")).unwrap();
    assert!(answers.contains("OemPreinstall") && !answers.contains("ComputerType"), "{answers}");
}

#[test]
fn the_ip35_adapter_script_puts_ioc3net_on_the_io_boards_bus() {
    let dir = work("iocbus");
    let cd = Cd::nt().write(&dir);
    for (machine, bus) in [("ip35", 1), ("ip27", 0)] {
        let out = build(&dir, machine, &cd, &[]).unwrap();
        let inf = String::from_utf8(read(&out, "MIPS/OEMNADI3.INF")).unwrap();
        assert!(inf.lines().any(|l| l.split_whitespace().collect::<Vec<_>>() == ["BusNumberDefault", "=", &bus.to_string()]), "{machine}: {inf}");
    }
}

#[test]
fn setups_adapter_search_is_told_our_pci_ids() {
    let dir = work("hints");
    let cd = Cd::nt().write(&dir);
    for (machine, lines) in [("ip35", &["ioc3net = 0x000310a9", "bcm570x = 0x164514e4"][..]), ("ip27", &["ioc3net = 0x000310a9"])] {
        let out = build(&dir, machine, &cd, &[]).unwrap();
        let hints = String::from_utf8(read(&out, "MIPS/SGIOEMDH.INF")).unwrap();
        assert_eq!(hints, format!("[PCI]\r\n{}\r\n", lines.join("\r\n")), "{machine}");
        let sif = String::from_utf8(read(&out, "MIPS/TXTSETUP.SIF")).unwrap();
        assert_eq!(sif.matches("sgioemdh.inf = 1,,,,,,,20,0,0,netoemdh.inf\r\n").count(), 1, "{machine}: {sif}");
    }
}

#[test]
fn the_added_text_mode_lines_are_the_originals_plus_ours_in_the_files_own_line_endings() {
    let dir = work("sif");
    let cd = Cd::nt().write(&dir);
    let out = build(&dir, "ip35", &cd, &[]).unwrap();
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
    let out = build(&dir, "ip32", &cd, &["--set", "UserData.ComputerName=NT1"]).unwrap();
    let text = String::from_utf8(read(&out, "MIPS/WINNT.SIF")).unwrap();
    let line = text.lines().find(|l| l.trim_start().to_lowercase().starts_with("computername")).unwrap();
    assert!(line.contains("NT1"), "{line}");
    for bad in ["UserData.ComputerName=a;b", "UserData.Nope=1", "Nosuch.ComputerName=x", "ComputerName=x"] {
        let e = build(&dir, "ip32", &cd, &["--set", bad]).unwrap_err();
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
    let e = sgimkiso::run(&args(&["--machine", "ip35", "--nt-iso", cd.to_str().unwrap(), "--drivers", empty.to_str().unwrap(), "-o", out.to_str().unwrap()])).unwrap_err();
    assert!(e.contains("hals/ip35.dll") && e.contains("ioc3kbd.sys"), "{e}");
    assert!(!out.exists());
}

#[test]
fn an_existing_output_is_kept_without_force() {
    let dir = work("force");
    let cd = Cd::nt().write(&dir);
    let out = build(&dir, "ip32", &cd, &[]).unwrap();
    let drivers = fake_drivers(&dir, "ip32");
    let e = sgimkiso::run(&args(&["--machine", "ip32", "--nt-iso", cd.to_str().unwrap(), "--drivers", drivers.to_str().unwrap(), "-o", out.to_str().unwrap()])).unwrap_err();
    assert!(e.contains("exists"), "{e}");
}

#[test]
fn a_driver_that_collides_with_a_retail_name_is_refused() {
    let dir = work("collide");
    let cd = Cd::nt().with("MIPS/IOC3KBD.SYS", b"theirs".to_vec()).write(&dir);
    let e = build(&dir, "ip35", &cd, &[]).unwrap_err();
    assert!(e.contains("MIPS/IOC3KBD.SYS"), "{e}");
}

/// Unattended text mode names the HAL in its answer file, but a storage controller is still found from the firmware's identifier: the ISP12160 machines
/// stopped at the mass-storage screen when only the interactive CD mapped it.
#[test]
fn the_unattended_cd_maps_the_storage_controllers_the_firmware_reports() {
    let dir = work("unattended-scsi");
    let cd = Cd::nt().write(&dir);
    let out = build(&dir, "ip35", &cd, &[]).unwrap();
    let sif = String::from_utf8_lossy(&read(&out, "MIPS/TXTSETUP.SIF")).to_string();
    for want in ["ql12160 = *QL12160", "ql12160 = ql12160.sys,4"] {
        assert!(sif.contains(want), "TXTSETUP.SIF lacks {want}");
    }
    assert!(!sif.contains("SGI_IP35_MP"), "the unattended CD names its HAL in WINNT.SIF, not TXTSETUP.SIF");
}

#[test]
fn the_indigo2s_flash_image_goes_to_the_boot_directory_as_the_indys_does() {
    let dir = work("boot-ip22");
    let cd = Cd::nt().write(&dir);
    let bf = dir.join("bootfiles");
    std::fs::create_dir_all(&bf).unwrap();
    std::fs::write(bf.join("flash-ip22.bin"), b"indigo2").unwrap();
    let out = build(&dir, "ip22", &cd, &["--boot-files", bf.to_str().unwrap()]).unwrap();
    assert_eq!(read(&out, "SHOJI/IP22.BIN"), b"indigo2");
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
    let out = build(&dir, "ip35", &cd, &["--boot-files", bf.to_str().unwrap(), "--boot-disk", disk.to_str().unwrap()]).unwrap();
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
    assert!(build(&dir, "ip35", &cd, &["--boot-files", empty.to_str().unwrap()]).unwrap_err().contains("none of"));
    std::fs::write(bf.join("prom.bin"), b"o2").unwrap();
    assert!(build(&dir, "ip32", &cd, &["--boot-files", bf.to_str().unwrap(), "--boot-disk", disk.to_str().unwrap()]).unwrap_err().contains("--boot-disk"));
}

#[test]
fn the_disk_has_arcinsts_layout_and_the_local_source_on_d() {
    let dir = work("disk");
    let cd = Cd::nt().write(&dir);
    let disk = dir.join("disk.raw");
    let out = build(&dir, "ip35", &cd, &["--disk", disk.to_str().unwrap()]).unwrap();
    let mut f = std::fs::File::open(&disk).unwrap();
    assert_eq!(f.metadata().unwrap().len(), 2 << 30);
    let mut mbr = [0u8; 512];
    std::io::Read::read_exact(&mut f, &mut mbr).unwrap();
    assert_eq!(&mbr[510..], [0x55, 0xaa]);
    assert_eq!((mbr[450], mbr[466]), (6, 5));
    assert_eq!(u32::from_le_bytes(mbr[454..458].try_into().unwrap()), 32);
    // D: read back by following its FAT chains, and compared with the CD's own bytes
    let d = sgimkiso::disk::read_d(&disk).unwrap();
    assert_eq!(d["$WIN_NT$.~LS/MIPS/SETUPLDR"], b"loader");
    assert_eq!(d["$WIN_NT$.~LS/MIPS/KBDUS.DLL"], b"kbd");
    assert_eq!(d["$WIN_NT$.~LS/KBDUS.DLL"], b"kbd");
    assert_eq!(d["$WIN_NT$.~LS/MIPS/DRIVERS/SUB.TXT"], b"nested");
    assert_eq!(d["$WIN_NT$.~LS/MIPS/SINDOWS.DLL"], b"fake hal");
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
    build(&dir, "ip35", &cd, &["--disk", disk.to_str().unwrap()]).unwrap();
    for (name, skip, count) in [("sys", 32u64, 12256u64), ("d", 12320, 4181984)] {
        let part = dir.join(format!("{name}.part"));
        let r = std::process::Command::new("dd").args([&format!("if={}", disk.display()), &format!("of={}", part.display()), "bs=1M", "iflag=skip_bytes,count_bytes", &format!("skip={}", skip * 512), &format!("count={}", count * 512), "conv=sparse", "status=none"]).status().unwrap();
        assert!(r.success());
        let r = std::process::Command::new("fsck.fat").arg("-n").arg(&part).output().unwrap();
        assert!(r.status.success(), "{name}: {}{}", String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&r.stderr));
        std::fs::remove_file(&part).unwrap();
    }
}

/// The CD edits for a tree, read from the synthetic CD as the tool reads them.
fn cd_edits(cd: &Path, tree: &oem::Tree, set: &oem::Set) -> cdedit::Edits {
    let mut i = Iso::open(cd).unwrap();
    let mut read = |p: &str| -> Result<Vec<u8>, String> {
        match i.root.find(p).map(|n| n.kind.clone()) {
            Some(Kind::File(Data::Iso { lba, size })) => i.read_file(lba, size).map_err(|e| e.to_string()),
            _ => Err(format!("no {p}")),
        }
    };
    cdedit::build(&mut read, tree, set, SIF).unwrap()
}

#[test]
fn verification_catches_a_changed_microsoft_file_a_stray_file_and_a_missing_manifest_file() {
    let dir = work("verify");
    let cd = Cd::nt().write(&dir);
    let out = build(&dir, "ip32", &cd, &[]).unwrap();
    let set = sgimkiso::embedded::answer_set("ip32/family");
    let drivers = fake_drivers(&dir, "ip32");
    let mut i = Iso::open(&cd).unwrap();
    let before = sgimkiso::hash_all(&mut i).unwrap();
    let old = SIF.as_bytes().to_vec();
    let sif_cd = Iso::open(&cd).unwrap();
    let cdinfo = oem::Cd::new(sif_cd.root.files().into_iter().map(|f| f.0), SIF.to_string());
    let tree = oem::build(&oem::Options { set: &set, drivers_dir: &drivers, port: "ip32", bench: false, interactive: false }, &cdinfo).unwrap();
    let after = sgimkiso::hash_all(&mut Iso::open(&out).unwrap()).unwrap();
    let new = read(&out, "MIPS/TXTSETUP.SIF");
    let edits = cd_edits(&cd, &tree, &set);
    assert!(oem::verify(&tree, &before, &after, &old, &new, &[], &edits).is_empty());
    let mut bad = after.clone();
    bad.insert("MIPS/SETUPLDR".into(), "0".repeat(64));
    bad.insert("STRAY.TXT".into(), "1".repeat(64));
    bad.remove("MIPS/WINNT.SIF");
    let p = oem::verify(&tree, &before, &bad, &old, &new, &[], &edits);
    assert!(p.iter().any(|m| m.contains("SETUPLDR") && m.contains("differs")), "{p:?}");
    assert!(p.iter().any(|m| m.contains("STRAY.TXT")), "{p:?}");
    assert!(p.iter().any(|m| m.contains("WINNT.SIF") && m.contains("missing")), "{p:?}");
    let mut changed = SIF.replace("g364     = *G364", "g364     = *G365").into_bytes();
    changed.extend(b"");
    let p = oem::verify(&tree, &before, &after, &old, &changed, &[], &edits);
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
    for (name, ..) in sgimkiso::FAMILIES {
        for blank in [false, true] {
        let out = if blank { build_blank } else { build }(&dir, name, &cd, &["--manifest", dir.join("m.toml").to_str().unwrap()]).unwrap();
        std::fs::write(dir.join("in.sif"), SIF).unwrap();
        let r = std::process::Command::new("python3").arg("-I").arg(&tool).arg(dir.join("in.sif")).arg(dir.join("m.toml")).arg(dir.join("py.sif")).output().unwrap();
        assert!(r.status.success(), "{name}: {}", String::from_utf8_lossy(&r.stderr));
        // the marks (`; sgimkiso` comment lines) are the Rust tool's own
        let unmarked: Vec<u8> = read(&out, "MIPS/TXTSETUP.SIF").split_inclusive(|&c| c == b'\n').filter(|l| !l.starts_with(b"; sgimkiso")).flatten().copied().collect();
        assert_eq!(std::fs::read(dir.join("py.sif")).unwrap(), unmarked, "{name} blank={blank}");
        }
    }
}

#[test]
fn a_cd_for_a_blank_disk_names_its_hal_in_txtsetup_sif_and_is_not_unattended() {
    let dir = work("blank");
    let cd = Cd::nt().write(&dir);
    let blank = build_blank(&dir, "ip32", &cd, &[]).unwrap();
    let sif = String::from_utf8(read(&blank, "MIPS/TXTSETUP.SIF")).unwrap();
    for want in ["sgi_ip32 = SGI-IP32\r\n", "sgi_ip32 = windo2.dll, ,hal.dll\r\n", "sgi_ip32 = windo2.dll\r\n", "windo2.dll = 1,,,,,,_x,1,3\r\n", "aic78xx = *AIC78XX\r\n"] {
        assert!(sif.contains(want), "{want:?} is not in\n{sif}");
    }
    assert_eq!(read(&blank, "MIPS/WINDO2.DLL"), b"fake hal");
    // an answer file would make GUI mode unattended, and it then stops (Setup finds no `MsDosInitiated`)
    let names: Vec<String> = Iso::open(&blank).unwrap().root.files().into_iter().map(|f| f.0).collect();
    assert!(!names.iter().any(|n| n.ends_with("WINNT.SIF")), "{names:?}");
    let prepared = String::from_utf8(read(&build(&dir, "ip32", &cd, &[]).unwrap(), "MIPS/TXTSETUP.SIF")).unwrap();
    assert!(!prepared.contains("sgi_ip32"), "the prepared-disk CD takes its HAL from txtsetup.oem: {prepared}");
}

#[test]
fn a_cd_for_a_blank_disk_does_not_log_on_for_the_user() {
    let dir = work("blank-logon");
    let cd = Cd::nt().write(&dir);
    let blank = build_blank(&dir, "ip35", &cd, &[]).unwrap();
    let names: Vec<String> = Iso::open(&blank).unwrap().root.files().into_iter().map(|f| f.0).collect();
    assert!(!names.iter().any(|n| n.ends_with("AUTOLOGN.INF")), "{names:?}");
    let cmds = String::from_utf8(read(&blank, "$OEM$/CMDLINES.TXT")).unwrap();
    assert!(!cmds.to_uppercase().contains("AUTOLOGN") && cmds.contains("KBDPORT.INF"), "{cmds}");
    // the prepared-disk CD still carries it: the unattended install has nobody to log on
    let cmds = String::from_utf8(read(&build(&dir, "ip35", &cd, &[]).unwrap(), "$OEM$/CMDLINES.TXT")).unwrap();
    assert!(cmds.contains("AUTOLOGN.INF"), "{cmds}");
}

#[test]
fn only_the_blank_disk_cd_gives_a_display_default_settings() {
    let dir = work("display-defaults");
    let cd = Cd::nt().write(&dir);
    // NT keeps a service's DefaultSettings over the answer file's [Display], so the unattended CD must not carry any
    for (cd_of, want) in [(build as fn(&Path, &str, &Path, &[&str]) -> Result<PathBuf, String>, false), (build_blank, true)] {
        let out = cd_of(&dir, "ip27", &cd, &[]).unwrap();
        let oem = String::from_utf8(read(&out, "$OEM$/TEXTMODE/TXTSETUP.OEM")).unwrap();
        assert_eq!(oem.contains("DefaultSettings.XResolution"), want, "{oem}");
        let hive = sgimkiso::hive::Hive::open(read(&out, "MIPS/SYSTEM")).unwrap().dump().unwrap();
        assert_eq!(hive["\\controlset001\\services\\rad4\\device0"].contains_key("defaultsettings.xresolution"), want);
    }
}

#[test]
fn an_attended_disk_has_no_answer_file_product_key_or_autologon() {
    let dir = work("attended");
    let cd = Cd::nt().write(&dir);
    let disk = dir.join("ip35.disk");
    let out = build(&dir, "ip35", &cd, &["--disk", disk.to_str().unwrap(), "--attended"]).unwrap();
    let names: Vec<String> = Iso::open(&out).unwrap().root.files().into_iter().map(|f| f.0).collect();
    let d = sgimkiso::disk::read_d(&disk).unwrap();
    for n in names.iter().chain(d.keys()) {
        assert!(!n.ends_with("WINNT.SIF") && !n.ends_with("AUTOLOGN.INF"), "{n}");
    }
    for (n, data) in &d {
        let text = String::from_utf8_lossy(data).to_uppercase();
        for bad in ["PRODUCTID", "AUTOADMINLOGON", "AUTOLOGN.INF"] {
            assert!(!text.contains(bad), "{n} holds {bad}");
        }
    }
    // Setup finds the HAL with nothing to name it but TXTSETUP.SIF
    assert!(String::from_utf8_lossy(&d["$WIN_NT$.~LS/MIPS/TXTSETUP.SIF"]).contains("sindows.dll, ,hal.dll"));
    // an answer to a file that is left out would be dropped silently
    let e = sgimkiso::parse(&["--attended", "--set", "UserData.ComputerName=NT1"].map(String::from)).unwrap_err();
    assert!(e.contains("--attended"), "{e}");
}

#[test]
fn a_machine_name_is_not_a_choice_and_an_ip_family_is_required() {
    let a = |l: &[&str]| sgimkiso::parse(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    let base = ["--nt-iso", "a.iso", "--drivers", "d", "-o", "o.iso"];
    for bad in [&["origin300"][..], &["--family", "ip35"], &["--answer-set", "x"], &["--display", "rad4"], &["--driver", "rad4"]] {
        let e = a(&[bad, &base[..]].concat()).unwrap_err();
        assert!(e.contains("unknown argument") || e.contains("is required"), "{bad:?}: {e}");
    }
    assert!(a(&base).unwrap_err().contains("--machine is required"));
    let e = a(&["--machine", "indy"]).unwrap_err();
    assert!(e.contains("not an IP family") && e.contains("ip22 ip27 ip30 ip32 ip35"), "{e}");
    assert_eq!(a(&[&["--machine", "ip35"][..], &base[..]].concat()).unwrap().machine.as_deref(), Some("ip35"));
}

/// The stage's trees (devarc and the HAL crates) are where the identifiers the CD maps come from; each family's tables must name only what a tree says.
const TREE_SOURCES: [(&str, &[&str]); 5] = [
    ("ip22", &["devarc/src/ip22.rs", "ip22/hal/src/nodes.rs", "crates/gr2/src/display.rs", "crates/mgras/src/display.rs"]),
    ("ip27", &["devarc/src/ip27.rs", "crates/rad4/src/display.rs", "crates/mgras/src/display.rs", "crates/kona/src/display.rs"]),
    ("ip30", &["devarc/src/ip30.rs", "crates/mgras/src/display.rs", "crates/odsy/src/display.rs"]),
    ("ip32", &["devarc/src/o2tree.rs"]),
    ("ip35", &["devarc/src/ip35.rs", "ip35/hal/src/stage_nodes.rs", "crates/odsy/src/display.rs", "crates/kona/src/display.rs"]),
];

/// An unattended answer file's OEM mass-storage entry loads that driver on every machine of the family, so it may only name a controller all of them have;
/// the Origin 300's bench machine has none of the ISP12160, whose driver then took SCSI port 0 and stopped text mode with 0x7B.
#[test]
fn a_family_answer_file_forces_no_storage_driver_some_of_its_machines_lack() {
    let sif = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ip35/family/winnt.sif")).unwrap();
    assert!(!sif.contains("[MassStorageDrivers]"), "ip35's winnt.sif forces a storage driver");
}

#[test]
fn every_family_cd_maps_what_the_firmware_reports_and_nothing_a_tree_does_not_say() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = work("families");
    let cd = Cd::nt().write(&dir);
    // what each family must map for the machines it serves: the system, the storage the tree names and the keyboard
    let must: [(&str, &[&str]); 5] = [
        ("ip22", &["sgi_ip22 = SGI-IP22\r\n", "newport = *SGI-NEWPORT\r\n", "gr2 = *SGI-GR2\r\n", "mgras = *SGI-MGRAS\r\n", "wdhpc3 = *WD33C93\r\n", "wdhpc3 = wdhpc3.sys,4\r\n", "ioc2kbd = SGI-IOC2-KEYB\r\n"]),
        ("ip27", &["sgi_ip27_up = SGI-IP27\r\n", "sgi_ip27_mp = SGI-IP27_mp\r\n", "ioc3kbd = SGI-IOC3-KEYB\r\n", "rad4 = *SGI-RAD4\r\n", "mgras = *SGI-MGRAS\r\n", "kona = *SGI-KONA\r\n"]),
        ("ip30", &["sgi_ip30_up = SGI-IP30\r\n", "sgi_ip30_mp = SGI-IP30_mp\r\n", "ioc3kbd = SGI-IOC3-KEYB\r\n"]),
        ("ip32", &["sgi_ip32 = SGI-IP32\r\n", "aic78xx = *AIC78XX\r\n", "macekbd = SGI-MACE-KEYB\r\n"]),
        ("ip35", &["sgi_ip35_up = SGI-IP35\r\n", "sgi_ip35_mp = SGI-IP35_mp\r\n", "odsy = *SGI-ODSY\r\n", "kona = *SGI-KONA\r\n", "ql12160 = *QL12160\r\n", "ql12160 = ql12160.sys,4\r\n", "ioc3kbd = SGI-IOC3-KEYB\r\n", "usbohci = SGI-USB-KEYB\r\n", "ioc4kbd = SGI-IOC4-KEYB\r\n"]),
    ];
    for (family, want) in must {
        let out = build_blank(&dir, family, &cd, &[]).unwrap_or_else(|e| panic!("{family}: {e}"));
        let new = String::from_utf8(read(&out, "MIPS/TXTSETUP.SIF")).unwrap();
        for w in want {
            assert!(new.contains(w), "{family}: {w:?} is not in the CD's TXTSETUP.SIF");
        }
        let trees: String = TREE_SOURCES.iter().find(|t| t.0 == family).unwrap().1.iter().map(|f| std::fs::read_to_string(repo.join(f)).unwrap_or_else(|e| panic!("{f}: {e}"))).collect();
        let (_, set, _) = *sgimkiso::FAMILIES.iter().find(|f| f.0 == family).unwrap();
        let manifest: toml::Table = toml::from_str(&sif::latin1(&sgimkiso::embedded::answer_set(set)["manifest.toml"])).unwrap();
        for key in ["hal", "scsimap", "driver"] {
            for t in manifest.get(key).and_then(|v| v.as_array()).into_iter().flatten().filter_map(|t| t.as_table()) {
                for k in ["identifier", "pointer_identifier"] {
                    if let Some(id) = t.get(k).and_then(|v| v.as_str()) {
                        // a stock keyboard's pointer and the tree's own display id are literals in the tree's source; a system id ends in `_mp` when the stage says so
                        let (base, mp) = id.strip_suffix("_mp").map_or((id, false), |b| (b, true));
                        assert!(trees.contains(&format!("\"{base}\"")) || (key == "hal" && trees.contains("ID_ROOT") && trees.contains(&format!("{base:?}"))), "{family}: {id} ({key} {}) is in no tree source", t["name"]);
                        assert!(!mp || trees.contains("add_system("), "{family}: {id} needs a stage that names its system with add_system");
                    }
                }
            }
        }
    }
}

#[test]
fn a_storage_miniport_of_ours_is_mapped_loaded_and_listed_like_a_retail_one() {
    let t: toml::Table = toml::from_str("name = 'ql12160'\nclass = 'scsi'\nroutes = ['text']\nsys = 'build:ql12160.sys'\nidentifier = 'QL12160'\ndescription = 'SGI ISP12160 SCSI Controller'\n").unwrap();
    let add = sif::driver_lines(&[t], SIF).unwrap();
    let sec = |n: &str| add.iter().find(|a| a.0 == n).map(|a| a.1.clone()).unwrap_or_default();
    assert_eq!(sec("Map.SCSI"), ["ql12160 = *QL12160"]);
    assert_eq!(sec("SCSI.Load"), ["ql12160 = ql12160.sys,4"]);
    assert_eq!(sec("SCSI"), ["ql12160 = \"SGI ISP12160 SCSI Controller\""]);
    assert_eq!(sec("SourceDisksFiles.mips"), ["ql12160.sys = 1,,,,,,_x,4,1"]);
    // a retail driver's map names no file of ours
    let stock: toml::Table = toml::from_str("name = 'aic78xx'\nclass = 'scsi'\nroutes = ['text']\nidentifier = 'AIC78XX'\n").unwrap();
    let add = sif::driver_lines(&[stock], SIF).unwrap();
    assert_eq!(add.iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["Map.SCSI"]);
}

/// The families whose machines have one or several processors: Setup picks the uniprocessor or multiprocessor kernel and HAL from the firmware's system identifier,
/// which the stage ends with `_mp` for more than one processor.
const CHOICE: [(&str, &str, &str); 3] = [("ip27", "origint.dll", "SGI-IP27"), ("ip30", "octant.dll", "SGI-IP30"), ("ip35", "sindows.dll", "SGI-IP35")];

#[test]
fn setup_picks_the_uniprocessor_or_multiprocessor_computer_from_the_firmwares_identifier_on_either_kind_of_cd() {
    let dir = work("updown");
    let cd = Cd::nt().write(&dir);
    for (family, file, id) in CHOICE {
        for blank in [false, true] {
            let out = if blank { build_blank } else { build }(&dir, family, &cd, &[]).unwrap();
            let sif = String::from_utf8(read(&out, "MIPS/TXTSETUP.SIF")).unwrap();
            let (up, mp) = (format!("sgi_{}_up", &family), format!("sgi_{}_mp", &family));
            for want in [format!("{up} = {id}\r\n"), format!("{mp} = {id}_mp\r\n"), format!("{up} = {file}, ,hal.dll\r\n"), format!("{mp} = {file}, ,hal.dll\r\n"), format!("{up} = {file}\r\n"), format!("{mp} = {file}\r\n")] {
                assert!(sif.contains(&want), "{family} blank={blank}: {want:?} is not in the CD's TXTSETUP.SIF");
            }
            // both computers share one HAL file, listed once
            assert_eq!(sif.matches(&format!("{file} = 1,,,,,,_x,1,3\r\n")).count(), 1, "{family} blank={blank}");
            assert_eq!(read(&out, &format!("MIPS/{}", file.to_uppercase())), b"fake hal", "{family}");
            if !blank {
                let answers = String::from_utf8(read(&out, "MIPS/WINNT.SIF")).unwrap();
                assert!(!answers.contains("ComputerType"), "{family}: the answer file names a computer\n{answers}");
            }
        }
    }
}

#[test]
fn every_display_a_family_can_have_is_installed_and_registered_and_the_answer_file_names_them_all() {
    let dir = work("displays");
    let cd = Cd::nt().write(&dir);
    // the miniports each family carries: all of them, whatever one machine of the family has
    let want: [(&str, &[(&str, &str)]); 4] = [
        ("ip22", &[("newport", "newport"), ("gr2", "gr2"), ("mgras", "mgras")]),
        ("ip27", &[("rad4", "rad4disp"), ("mgras", "mgras"), ("kona", "kona")]),
        ("ip30", &[("mgras", "mgras"), ("odsy", "odsy")]),
        ("ip35", &[("odsy", "odsy"), ("kona", "kona")]),
    ];
    for (family, boards) in want {
        let out = build(&dir, family, &cd, &[]).unwrap();
        let cmdlines = String::from_utf8(read(&out, "$OEM$/CMDLINES.TXT")).unwrap().to_uppercase();
        let answers = String::from_utf8(read(&out, "MIPS/WINNT.SIF")).unwrap();
        let oem = String::from_utf8(read(&out, "$OEM$/TEXTMODE/TXTSETUP.OEM")).unwrap();
        let sif = String::from_utf8(read(&out, "MIPS/TXTSETUP.SIF")).unwrap();
        for (name, dll) in boards {
            let (n, d) = (name.to_uppercase(), dll.to_uppercase());
            // text mode: the board's files are on the OEM disk, its entry has the Device0 values, and the answer file names it
            assert_eq!(read(&out, &format!("$OEM$/TEXTMODE/{n}.SYS")), format!("fake {name}.sys").as_bytes(), "{family} {name}");
            assert_eq!(read(&out, &format!("$OEM$/TEXTMODE/{d}.DLL")), format!("fake {dll}.dll").as_bytes(), "{family} {name}");
            assert!(oem.contains(&format!("driver = d1, {name}.sys, {name}")), "{family} {name}: not in txtsetup.oem\n{oem}");
            assert!(oem.contains(&format!("\"{dll}\"")) && oem.contains("InstalledDisplayDrivers"), "{family} {name}: no Device0 value\n{oem}");
            let id = oem.lines().find(|l| l.starts_with(&format!("{n} = \""))).unwrap_or_else(|| panic!("{family} {name}: no [Display] entry\n{oem}"));
            let desc = id.split_once('=').unwrap().1.trim();
            assert!(answers.contains(&format!("{desc} = OEM")), "{family} {name}: the answer file does not name {desc}\n{answers}");
            // the loader maps the tree's identifier to the miniport
            assert!(sif.contains(&format!("{name} = *SGI-")), "{family} {name}: no [Map.Display] line");
            // the installed system: the INF run from cmdlines.txt registers the video service, so a board that was not detected is registered too
            assert!(cmdlines.contains(&format!(".\\{n}\\UNATTEND.INF")), "{family}: cmdlines.txt does not run {name}'s INF\n{cmdlines}");
            let inf = String::from_utf8(read(&out, &format!("$OEM$/{n}/UNATTEND.INF"))).unwrap();
            let reg = |k: &str, v: &str| format!("HKLM,\"SYSTEM\\CurrentControlSet\\Services\\{name}{k}\",{v}");
            // the INF copies the miniport and display DLL from beside it, so a board text mode did not pick is on the disk too
            assert_eq!(read(&out, &format!("$OEM$/{n}/{n}.SYS")), format!("fake {name}.sys").as_bytes(), "{family} {name}");
            assert_eq!(read(&out, &format!("$OEM$/{n}/{d}.DLL")), format!("fake {dll}.dll").as_bytes(), "{family} {name}");
            assert!(inf.contains("CopyFiles") && inf.contains(&format!("{name}.sys")) && inf.contains(&format!("{dll}.dll")), "{family} {name}: its INF does not copy the files\n{inf}");
            for line in [reg("", "\"Group\",0,\"Video\""), reg("", "\"Start\",0x00010001,1"), reg("", "\"ErrorControl\",0x00010001,0"), reg("\\Device0", &format!("\"InstalledDisplayDrivers\",0x00010000,\"{dll}\""))] {
                assert!(inf.contains(&line), "{family} {name}: {line} is not in its INF\n{inf}");
            }
        }
    }
}

#[test]
fn the_sgi_cd_edits_the_way_sgis_own_cd_did_and_keeps_everything_of_the_users() {
    let dir = work("sgicd");
    let cd = Cd::nt().write(&dir);
    let out = build_blank(&dir, "ip32", &cd, &[]).unwrap();
    let text = |p: &str| String::from_utf8(read(&out, p)).unwrap();
    // our files are listed in LAYOUT.INF with their size, in DOSNET.INF, and in TXTSETUP.SIF, each run marked as ours
    let layout = text("MIPS/LAYOUT.INF");
    assert!(layout.contains("windo2.dll = 1,,8,,,,_x,1,3\r\n") && layout.contains("crime.sys = 1,,"), "{layout}");
    assert!(layout.contains("; sgimkiso") && layout.contains("system = 1,,188416,"), "the CD's own lines stay, sizes included");
    let dosnet = text("MIPS/DOSNET.INF");
    assert_eq!(dosnet, "[Directories]\r\nd1 = MIPS\r\n\r\n[Files]\r\nd1,usetup.exe,system32\\smss.exe\r\n[SpaceRequirements]\r\nBootDrive = 1\r\n\r\n[Files]\r\nd1,old.sys\r\nd1,i8042prt.sys\r\n; sgimkiso: added for the SGI CD\r\nd1,crime.sys\r\nd1,crime.dll\r\nd1,macekbd.sys\r\nd1,macenet.sys\r\nd1,oemnadmc.inf\r\nd1,windo2.dll\r\n");
    assert!(text("MIPS/TXTSETUP.SIF").contains("; sgimkiso"));
    // an adapter is on the CD as Microsoft's own are: the OEMNAD script left in the source directory for the network pages, the miniport copied to system32\\drivers
    let sif = text("MIPS/TXTSETUP.SIF");
    assert!(sif.contains("oemnadmc.inf = 1,,,,,,,2,0,0\r\n") && sif.contains("macenet.sys = 1,,,,,,,4,1\r\n"), "{sif}");
    assert!(layout.contains("oemnadmc.inf = 1,,") && !layout.contains("oemnadmc.inf = 1,,,"), "LAYOUT.INF carries the script's size");
    let script = text("MIPS/OEMNADMC.INF");
    assert!(script.starts_with("; "), "the script is the adapter's oemsetup.inf");
    assert!(script.contains("1 = \"Windows NT Workstation CD-ROM\" , TAGFILE = cdrom_w.40") && !script.contains("driver disk"), "its source disk is the CD, so Setup does not ask for a driver disk");
    // DISPLAY.INF is the CD's text with our adapter, the cabinet is gone
    let display = text("MIPS/DISPLAY.INF");
    assert!(display.contains("jazzg364.Miniport = 12\r\n") && display.contains("[Mips.Mfg]"), "the CD's own text stays");
    for want in ["crime.Miniport = 12\r\n", " %SGI% SGI CRIME display adapter = crime\r\n", "%SGI% = SGI.Mfg\r\n", "SGI = \"Silicon Graphics\"\r\n", "HKR,, InstalledDisplayDrivers, %REG_MULTI_SZ%, crime\r\n", "AddService = crime, 0x00000002, crime_Generic_Service_Inst, crime_EventLog_Inst\r\n", "LoadOrderGroup = Video\r\n", "ServiceBinary  = %12%\\crime.sys\r\n"] {
        assert!(display.contains(want), "DISPLAY.INF lacks {want:?}");
    }
    assert!(Iso::open(&out).unwrap().root.find("MIPS/DISPLAY.IN_").is_none());
    // the hive template has the service and its Device0 beside every key it had
    let hive = sgimkiso::hive::Hive::open(read(&out, "MIPS/SYSTEM")).unwrap();
    assert!(hive.check().is_empty(), "{:?}", hive.check());
    let d = hive.dump().unwrap();
    assert_eq!(d["\\controlset001\\services\\crime\\device0"]["installeddisplaydrivers"].2, b"c\0r\0i\0m\0e\0\0\0\0\0");
    assert_eq!(d["\\controlset001\\services\\crime\\device0"]["vgacompatible"].2, [0, 0, 0, 0]);
    assert_eq!(d["\\controlset001\\services\\crime"]["group"].2, b"V\0i\0d\0e\0o\0\0\0");
    assert!(d.contains_key("\\controlset001\\services\\jazzg364"));
}

#[test]
fn a_cd_without_the_files_the_edits_start_from_is_refused() {
    let dir = work("noinputs");
    for gone in ["MIPS/LAYOUT.INF", "MIPS/DOSNET.INF", "MIPS/SYSTEM", "MIPS/DISPLAY.IN_"] {
        let cd = Cd::nt().without(gone).write(&dir);
        let e = build_blank(&dir, "ip32", &cd, &[]).unwrap_err();
        assert!(e.contains(gone), "{gone}: {e}");
    }
}

#[test]
fn a_hive_the_tool_cannot_extend_stops_the_build_and_leaves_no_cd() {
    let dir = work("badhive");
    let mut hive = common::template_hive();
    hive[0x1fc] ^= 1;
    let cd = Cd::nt().with("MIPS/SYSTEM", hive).write(&dir);
    let e = build_blank(&dir, "ip32", &cd, &[]).unwrap_err();
    assert!(e.contains("SYSTEM") && e.contains("checksum"), "{e}");
}
