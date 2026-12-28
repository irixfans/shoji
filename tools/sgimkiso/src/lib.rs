//! Remasters the user's own Windows NT 4.0 for MIPS CD into an install CD for one SGI IP family. Microsoft's files are only ever in the output.
pub mod cab;
pub mod cdedit;
pub mod disk;
pub mod embedded;
pub mod hive;
pub mod iso;
pub mod oem;
pub mod sif;
pub mod vh;

use iso::{Data, Iso, Kind, Node};
use oem::{Cd, Set};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The IP families, one CD each: (family, which is also the port whose HAL it installs; its answer-set directory; the machines it serves).
pub const FAMILIES: [(&str, &str, &str); 5] = [
    ("ip22", "ip22/family", "SGI Indy and Indigo2"),
    ("ip27", "ip27/family", "SGI Origin 200 and Origin 2000"),
    ("ip30", "ip30/family", "SGI Octane and Octane2"),
    ("ip32", "ip32/family", "SGI O2"),
    ("ip35", "ip35/family", "SGI Origin 300, Fuel, Origin 350, Tezro and Onyx 350"),
];
/// Boot files by port, as devarc/build.sh and chainload/*/build.sh name them, and their 8.3 names on the CD.
const BOOT: [(&str, &[(&str, &str)]); 4] = [
    ("ip22", &[("stub.elf", "STUB.ELF"), ("layer-ip22.bin", "LAYER22.BIN"), ("flash-ip24.bin", "IP24.BIN"), ("flash-ip22.bin", "IP22.BIN")]),
    ("ip27", &[("flash-ip27.bin", "IP27.BIN"), ("shim.elf", "SHIM.ELF"), ("layer-ip27.bin", "LAYER27.BIN")]),
    ("ip32", &[("prom.bin", "O2.BIN")]),
    ("ip35", &[("flash-ip35.bin", "IP35.BIN"), ("shim.elf", "SHIM.ELF"), ("layer-ip35.bin", "LAYER35.BIN")]),
];
/// The volume header's files for the Origin machines: the IP35 shim is also the `nt` program that commits the switch.
const VOLHDR: [(&str, &[(&str, &str)]); 2] = [("ip27", &[("shim", "shim.elf"), ("layer", "layer-ip27.bin")]), ("ip35", &[("shim", "shim.elf"), ("nt", "shim.elf"), ("layer", "layer-ip35.bin")])];
pub const BOOT_DIR: &str = "SHOJI";
/// The final NT 4.0 MIPS release: build 1381 with Service Pack 1, the only service pack Microsoft shipped for MIPS.
pub const FINAL: (u16, u16, u16, u16) = (4, 0, 1381, 1);
pub const SETUPLDR_SHA: &str = "2b0b64ea87d69090186ebc311c3f754141a01ebc3bbbf69be05c4655374f60f2";
const REQUIRED: [&str; 7] = ["MIPS/SETUPLDR", "MIPS/TXTSETUP.SIF", "CDROM_W.40", "MIPS/LAYOUT.INF", "MIPS/DOSNET.INF", "MIPS/SYSTEM", "MIPS/DISPLAY.IN_"];

#[derive(Default, Debug)]
pub struct Args {
    pub machine: Option<String>,
    pub nt_iso: Option<PathBuf>,
    pub drivers: Option<PathBuf>,
    pub output: Option<PathBuf>,
    pub disk: Option<PathBuf>,
    pub boot_files: Option<PathBuf>,
    pub boot_disk: Option<PathBuf>,
    pub manifest: Option<PathBuf>,
    pub sets: Vec<String>,
    pub bench: bool,
    pub attended: bool,
    pub force: bool,
    pub list: bool,
    pub help: bool,
}

pub const USAGE: &str = "usage: sgimkiso --machine IPNN --nt-iso NT.iso --drivers DIR -o OUT.iso [--disk OUT.raw [--attended]] [--boot-files DIR] [--boot-disk OUT.img]
       sgimkiso --list

Remasters your own Windows NT 4.0 for MIPS CD into an install CD for one SGI IP family: the CD's files byte for byte, its TXTSETUP.SIF with our HAL, display,
SCSI, keyboard and pointer lines inserted, and our HAL, drivers, txtsetup.oem, oemsetup.inf files and answer file (WINNT.SIF) laid over it. Setup picks
what suits the machine from the firmware's identifiers; there is nothing to choose per machine.

  --machine    the IP family: ip22 ip27 ip30 ip32 ip35 (see --list)
  --nt-iso     your NT 4.0 Workstation MIPS CD image
  --drivers    our built files: DIR/hals/ipNN.dll and DIR/drivers/*.sys, *.dll
  -o           the remastered CD
  --disk       also a 2 GiB disk laid out as arcinst leaves it, with the local source staged on D: from the remastered CD
  --attended   with --disk: no answer file, so Setup asks its own questions (CD key, password and the rest) and nobody is logged on by itself
  --boot-files a directory of built boot files (devarc's flash image or stage, the chain loader's shim and layer): copied to \\SHOJI on the CD
  --boot-disk  with --boot-files, a volume-header disk holding the chain loader (the stock PROM's `boot -f dksc(0,ID,8)shim`), for the Origin machines
  --set S.K=V  a key of the answer file, as UserData.ComputerName=NT1 (repeatable)
  --manifest   also write the built manifest (every added file with its SHA-256)
  --bench      the boot checks' extras (facts and bench batch); not for a user's CD
  --force      replace an output that exists
Nothing of Microsoft's is in this program; the files you give it are read, and the output holds the CD's files plus what this list names.";

pub fn parse(argv: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = argv.iter();
    while let Some(x) = it.next() {
        let mut val = |what: &str| it.next().cloned().ok_or(format!("{what} needs a value"));
        match x.as_str() {
            "--list" => a.list = true,
            "-h" | "--help" => a.help = true,
            "--bench" => a.bench = true,
            "--attended" => a.attended = true,
            "--force" => a.force = true,
            "--nt-iso" => a.nt_iso = Some(val(x)?.into()),
            "--drivers" => a.drivers = Some(val(x)?.into()),
            "-o" | "--output" => a.output = Some(val(x)?.into()),
            "--disk" => a.disk = Some(val(x)?.into()),
            "--boot-files" => a.boot_files = Some(val(x)?.into()),
            "--boot-disk" => a.boot_disk = Some(val(x)?.into()),
            "--manifest" => a.manifest = Some(val(x)?.into()),
            "--set" => a.sets.push(val(x)?),
            "--machine" => {
                let f = val(x)?;
                if !FAMILIES.iter().any(|t| t.0 == f) {
                    return Err(format!("{f} is not an IP family ({})", FAMILIES.iter().map(|t| t.0).collect::<Vec<_>>().join(" ")));
                }
                a.machine = Some(f);
            }
            other => return Err(format!("{other}: unknown argument")),
        }
    }
    if a.list || a.help {
        return Ok(a);
    }
    if a.attended && !a.sets.is_empty() {
        return Err("--set changes the answer file, which --attended leaves out".into());
    }
    for (flag, missing) in [("--machine", a.machine.is_none()), ("--nt-iso", a.nt_iso.is_none()), ("--drivers", a.drivers.is_none()), ("-o", a.output.is_none())] {
        if missing {
            return Err(format!("{flag} is required"));
        }
    }
    Ok(a)
}

pub fn warn(m: &str) {
    eprintln!("sgimkiso: warning: {m}");
}

/// The (a, b, c, d) of the first VS_FIXEDFILEINFO in a PE image's bytes.
pub fn file_version(data: &[u8]) -> Option<(u16, u16, u16, u16)> {
    let sig = [0xbd, 0x04, 0xef, 0xfe];
    let i = data.windows(4).position(|w| w == sig)?;
    let b = data.get(i + 8..i + 16)?;
    let (ms, ls) = (u32::from_le_bytes(b[..4].try_into().unwrap()), u32::from_le_bytes(b[4..].try_into().unwrap()));
    Some(((ms >> 16) as u16, ms as u16, (ls >> 16) as u16, ls as u16))
}

pub struct Inspected {
    pub version: Option<(u16, u16, u16, u16)>,
    pub product: String,
    pub setupldr: String,
    pub warnings: Vec<String>,
}

/// What the CD is. Errors when it is not a MIPS NT CD at all; a different build or product only warns.
pub fn inspect(iso: &mut Iso) -> Result<Inspected, String> {
    let missing: Vec<&str> = REQUIRED.iter().copied().filter(|p| iso.root.find(p).is_none()).collect();
    if !missing.is_empty() {
        return Err(format!("not an NT 4.0 MIPS CD: no {}", missing.join(", ")));
    }
    let mut read = |p: &str| -> Option<Vec<u8>> {
        match iso.root.find(p)?.kind {
            Kind::File(Data::Iso { lba, size }) => iso.read_file(lba, size).ok(),
            _ => None,
        }
    };
    let mut warnings = vec![];
    let version = read("MIPS/NTOSKRNL.EXE").and_then(|d| file_version(&d));
    match version {
        None => warnings.push("the CD's MIPS kernel carries no version, so its build is unknown; the answer sets ran only on the final NT 4.0 MIPS release (4.0.1381.1)".into()),
        Some(v) if v != FINAL => warnings.push(format!("the CD's MIPS kernel is {}.{}.{}.{}, not the final NT 4.0 MIPS release (4.0.1381.1, build 1381 with Service Pack 1); the answer sets ran only on that release, so Setup may fail", v.0, v.1, v.2, v.3)),
        _ => {}
    }
    let product = read("MIPS/PRODSPEC.INI")
        .and_then(|d| sif::latin1(&d).lines().find_map(|l| l.strip_prefix("Product=").map(|p| p.trim().to_string())))
        .unwrap_or_default();
    if !product.is_empty() && product != "Windows NT Workstation" {
        warnings.push(format!("the CD is {product}; the answer sets are for Workstation and only Workstation ran"));
    }
    let setupldr = oem::sha256(&read("MIPS/SETUPLDR").unwrap_or_default());
    if setupldr != SETUPLDR_SHA {
        warnings.push(format!("MIPS/SETUPLDR is not the loader the answer sets ran with (sha256 {}...)", &setupldr[..16]));
    }
    Ok(Inspected { version, product, setupldr, warnings })
}

struct HashW(Sha256);
impl Write for HashW {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.update(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// {PATH: sha256} of every file of an image.
pub fn hash_all(iso: &mut Iso) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for (p, d) in iso.root.files() {
        let h = match d {
            Data::Mem(v) => oem::sha256(&v),
            Data::Iso { lba, size } => {
                let mut w = HashW(Sha256::new());
                iso.copy_file(lba, size, &mut w).map_err(|e| format!("{p}: {e}"))?;
                oem::hex(&w.0.finalize())
            }
        };
        out.insert(p, h);
    }
    Ok(out)
}

/// The answer set with each SECTION.KEY=VALUE set in its winnt.sif, keeping the value's quotes if it had them.
pub fn apply_sets(set: &mut Set, sets: &[String]) -> Result<(), String> {
    if sets.is_empty() {
        return Ok(());
    }
    let mut text = sif::latin1(set.get("winnt.sif").ok_or("the answer set has no winnt.sif")?);
    for s in sets {
        let (lhs, val) = s.split_once('=').ok_or(format!("--set {s:?} is not SECTION.KEY=VALUE"))?;
        let (sec, key) = lhs.split_once('.').ok_or(format!("--set {s:?} is not SECTION.KEY=VALUE"))?;
        if val.is_empty() || val.len() > 64 || !val.chars().all(|c| c.is_ascii_alphanumeric() || " ._-".contains(c)) {
            return Err(format!("--set {s}: the value is limited to 1 to 64 letters, digits, space, dot, dash and underscore"));
        }
        let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let mut lines: Vec<String> = text.split(eol).map(String::from).collect();
        let mut in_sec = false;
        let mut done = false;
        for l in lines.iter_mut() {
            if let Some(n) = sif::section(l) {
                in_sec = n.eq_ignore_ascii_case(sec);
            } else if in_sec && !done {
                if let Some((k, v)) = l.split_once('=') {
                    if k.trim().eq_ignore_ascii_case(key) {
                        let lead = &v[..v.len() - v.trim_start().len()];
                        *l = format!("{k}={lead}{}", if v.contains('"') { format!("\"{val}\"") } else { val.to_string() });
                        done = true;
                    }
                }
            }
        }
        if !done {
            return Err(format!("--set {s}: winnt.sif has no {key} in [{sec}]"));
        }
        text = lines.join(eol);
    }
    set.insert("winnt.sif".into(), sif::unlatin1(&text));
    Ok(())
}

fn stage_boot_files(dir: &Path, port: &str, root: &mut Node) -> Result<Vec<(String, String, usize)>, String> {
    let wanted = BOOT.iter().find(|b| b.0 == port).map(|b| b.1).unwrap_or(&[]);
    let mut got = vec![];
    for (src, name) in wanted {
        let p = dir.join(src);
        if p.is_file() {
            let data = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            got.push((src.to_string(), name.to_string(), data.len()));
            root.insert(&format!("{BOOT_DIR}/{name}"), data)?;
        }
    }
    if got.is_empty() {
        return Err(format!("{} holds none of {}", dir.display(), wanted.iter().map(|w| w.0).collect::<Vec<_>>().join(", ")));
    }
    for (src, _) in wanted {
        if !got.iter().any(|g| g.0 == *src) {
            warn(&format!("{src} is not in {}, so it is not on the CD", dir.display()));
        }
    }
    Ok(got)
}

/// A file's bytes by path from an image, as `cdedit` asks for them.
fn reader(iso: &mut Iso) -> impl FnMut(&str) -> Result<Vec<u8>, String> + '_ {
    move |p| match iso.root.find(p).map(|n| n.kind.clone()) {
        Some(Kind::File(Data::Iso { lba, size })) => iso.read_file(lba, size).map_err(|e| format!("{p}: {e}")),
        Some(Kind::File(Data::Mem(v))) => Ok(v),
        _ => Err(format!("no {p}")),
    }
}

fn exists_check(p: &Path, force: bool) -> Result<(), String> {
    if p.exists() && !force {
        return Err(format!("{} exists (--force replaces it)", p.display()));
    }
    Ok(())
}

pub fn run(a: &Args) -> Result<(), String> {
    if a.help {
        println!("{USAGE}");
        return Ok(());
    }
    if a.list {
        for (f, d, label) in FAMILIES {
            println!("{f:5} {label}: answer set {d}, HAL hals/{f}.dll");
        }
        return Ok(());
    }
    let (family, nt_path, drivers, out_path) = (a.machine.as_deref().unwrap(), a.nt_iso.as_deref().unwrap(), a.drivers.as_deref().unwrap(), a.output.as_deref().unwrap());
    let (port, set_dir, label) = *FAMILIES.iter().find(|f| f.0 == family).unwrap();
    let mut src = Iso::open(nt_path).map_err(|e| format!("{}: {e}", nt_path.display()))?;
    let info = inspect(&mut src).map_err(|e| format!("{}: {e}", nt_path.display()))?;
    for w in &info.warnings {
        warn(w);
    }
    let v = info.version.map(|v| format!("{}.{}.{}.{}", v.0, v.1, v.2, v.3)).unwrap_or("unknown build".into());
    println!("sgimkiso: CD {}: {}, MIPS kernel {v}, SETUPLDR sha256 {}...", nt_path.display(), if info.product.is_empty() { "unnamed product" } else { &info.product }, &info.setupldr[..16]);
    exists_check(out_path, a.force)?;
    if let Some(d) = &a.disk {
        exists_check(d, a.force)?;
    }
    let mut set = embedded::answer_set(set_dir);
    if !set.contains_key("manifest.toml") {
        return Err(format!("{set_dir} has no manifest.toml"));
    }
    apply_sets(&mut set, &a.sets)?;
    let interactive = a.disk.is_none() || a.attended;
    // every build the set asks for must be in DRIVERS before anything is written
    let manifest = oem::manifest(&set)?;
    let missing: Vec<String> = oem::needed_builds(&manifest, &oem::entries_of(&manifest)).into_iter().filter_map(|n| oem::resolve_build(drivers, port, &n).err()).collect();
    if !missing.is_empty() {
        return Err(format!("{} lacks {} (the layout is hals/{port}.dll and drivers/NAME)", drivers.display(), missing.join(", ")));
    }
    let old_sif = match src.root.find(oem::SIF_DEST).map(|n| n.kind.clone()) {
        Some(Kind::File(Data::Iso { lba, size })) => src.read_file(lba, size).map_err(|e| e.to_string())?,
        _ => return Err("the CD has no MIPS/TXTSETUP.SIF".into()),
    };
    let cd = Cd::new(src.root.files().into_iter().map(|f| f.0), sif::latin1(&old_sif));
    let mut tree = oem::build(&oem::Options { set: &set, drivers_dir: drivers, port, bench: a.bench, interactive }, &cd)?;
    // attended Setup asks its own questions; an answer file on the CD makes GUI mode unattended
    if interactive {
        tree.files.retain(|f| f.entry.dest != "MIPS/WINNT.SIF");
    }

    let mut root = src.root.clone();
    let new_sif = sif::unlatin1(&cdedit::mark(&sif::latin1(&old_sif), &sif::latin1(&sif::extended(&old_sif, &tree.sif)?)));
    root.replace(oem::SIF_DEST, new_sif.clone())?;
    let edits = cdedit::build(&mut reader(&mut src), &tree, &set, &sif::latin1(&old_sif))?;
    for (p, d) in &edits.replace {
        root.replace(p, d.clone())?;
    }
    for p in &edits.remove {
        root.remove(p)?;
    }
    for (p, d) in &edits.add {
        root.insert(p, d.clone())?;
    }
    for f in &tree.files {
        root.insert(&f.entry.dest, f.data.clone())?;
    }
    let boot = match &a.boot_files {
        Some(d) => stage_boot_files(d, port, &mut root)?,
        None => vec![],
    };
    let parent = out_path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let part = parent.join(format!(".sgimkiso.{}.part", std::process::id()));
    let pvd = src.pvd;
    let result = (|| -> Result<Vec<String>, String> {
        iso::write(&part, &root, &pvd, Some(&mut src)).map_err(|e| format!("writing the CD: {e}"))?;
        // the output is read back with the reader, not the writer's tree
        let mut out = Iso::open(&part).map_err(|e| format!("the output does not read back: {e}"))?;
        let before = hash_all(&mut src)?;
        let after = hash_all(&mut out)?;
        let extra: Vec<String> = boot.iter().map(|b| format!("{BOOT_DIR}/{}", b.1)).collect();
        let mut bad = oem::verify(&tree, &before, &after, &old_sif, &new_sif, &extra, &edits);
        bad.extend(cdedit::verify(&mut reader(&mut src), &mut reader(&mut out), &edits));
        if !bad.is_empty() {
            return Err(format!("the output fails its own check:\n{}", bad.join("\n")));
        }
        if let Some(d) = &a.disk {
            let files = disk_files(&out, &tree);
            disk::write(d, &files, &mut out).map_err(|e| format!("writing the disk: {e}"))?;
        }
        let edited = edits.replace.len() + edits.remove.len();
        let mut lines = vec![format!("{} files of the CD are as on the CD, byte for byte (checked)", before.len() - 1 - edited), format!("{} has {} added lines and every original line unchanged (checked)", oem::SIF_DEST, new_sif.iter().filter(|&&c| c == b'\n').count() as i64 - old_sif.iter().filter(|&&c| c == b'\n').count() as i64)];
        for (p, d) in &edits.replace {
            lines.push(format!("edited {p}: the CD's {} plus ours ({} bytes, checked)", if p == cdedit::SYSTEM { "keys and values" } else { "lines" }, d.len()));
        }
        for (p, d) in &edits.add {
            lines.push(format!("added {p}, the CD's {} expanded with ours added ({} bytes, checked)", cdedit::DISPLAY_CAB, d.len()));
        }
        for p in &edits.remove {
            lines.push(format!("removed {p}, which {} replaces", edits.add.first().map(|a| a.0.as_str()).unwrap_or("?")));
        }
        let mut ours: Vec<&oem::Out> = tree.files.iter().collect();
        ours.sort_by(|a, b| a.entry.dest.cmp(&b.entry.dest));
        for f in ours {
            lines.push(format!("added {} ({} bytes, sha256 {})", f.entry.dest, f.data.len(), &f.sha256[..12]));
        }
        for (s, n, len) in &boot {
            lines.push(format!("added {BOOT_DIR}/{n} ({len} bytes), the boot file {s}"));
        }
        Ok(lines)
    })();
    let lines = match result {
        Ok(l) => l,
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
    };
    std::fs::rename(&part, out_path).map_err(|e| format!("{}: {e}", out_path.display()))?;
    if let Some(d) = &a.boot_disk {
        boot_disk(d, port, &boot, a.boot_files.as_deref())?;
    }
    if let Some(m) = &a.manifest {
        std::fs::write(m, &tree.manifest).map_err(|e| format!("{}: {e}", m.display()))?;
    }
    println!("sgimkiso: {label}: wrote {} ({} bytes)", out_path.display(), std::fs::metadata(out_path).map(|m| m.len()).unwrap_or(0));
    for l in lines {
        println!("sgimkiso:   {l}");
    }
    if let Some(d) = &a.disk {
        println!("sgimkiso: wrote {}: arcinst's layout, the CD's \\MIPS and our OEM tree staged on D: as the local source", d.display());
    }
    if let Some(d) = &a.boot_disk {
        println!("sgimkiso: wrote {}: the chain loader in a volume header", d.display());
    }
    Ok(())
}

/// What winnt32 /b would leave on D: the CD's \MIPS files in \$WIN_NT$.~LS\MIPS, KBDUS.DLL in \$WIN_NT$.~LS, and the OEM tree under \$WIN_NT$.~LS\$OEM$.
fn disk_files(out: &Iso, tree: &oem::Tree) -> Vec<(String, Data)> {
    let mut v = vec![];
    let all = out.root.files();
    for (p, d) in &all {
        if p.starts_with("MIPS/") {
            v.push((format!("{}/{p}", disk::LOCAL_SRC), d.clone()));
        }
        if p == "MIPS/KBDUS.DLL" {
            v.push((format!("{}/KBDUS.DLL", disk::LOCAL_SRC), d.clone()));
        }
    }
    for f in &tree.files {
        if f.entry.dest.starts_with(oem::OEM) {
            v.push((format!("{}/{}", disk::LOCAL_SRC, f.entry.dest), Data::Mem(f.data.clone())));
        }
    }
    v
}

fn boot_disk(path: &Path, port: &str, boot: &[(String, String, usize)], dir: Option<&Path>) -> Result<(), String> {
    let (Some(vol), Some(dir)) = (VOLHDR.iter().find(|v| v.0 == port).map(|v| v.1), dir) else {
        return Err(format!("--boot-disk needs --boot-files with the chain loader of an Origin machine ({})", VOLHDR.iter().map(|v| v.0).collect::<Vec<_>>().join(", ")));
    };
    let absent: Vec<&str> = vol.iter().map(|v| v.1).filter(|f| !boot.iter().any(|b| b.0 == *f)).collect();
    if !absent.is_empty() {
        return Err(format!("--boot-disk needs {} in --boot-files", absent.join(", ")));
    }
    let mut files = vec![];
    for (n, f) in vol {
        files.push((n.to_string(), std::fs::read(dir.join(f)).map_err(|e| format!("{f}: {e}"))?));
    }
    std::fs::write(path, vh::build(&files, 4194304)?).map_err(|e| format!("{}: {e}", path.display()))
}
