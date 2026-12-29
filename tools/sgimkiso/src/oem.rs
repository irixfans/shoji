//! The OEM tree of one machine, a port of tools/ntsetup/mkoem's `build` and `verify`: the files our answer set puts on the CD, from its manifest.toml.
//! `lint` here holds the checks that keep Microsoft's files untouched; the full answer-file lint stays in mkoem and runs in CI.
use crate::cdedit::Edits;
use crate::sif;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use toml::{Table, Value};

pub const SIF_DEST: &str = "MIPS/TXTSETUP.SIF";
pub const OEM: &str = "$OEM$/";
pub const TEXTMODE: &str = "$OEM$/TEXTMODE/";
pub const OEM_DISK_LABEL: &str = "SGI Windows NT Drivers";
const FAMILY_TAGS: [(&str, &str); 5] = [("ip22", "windy.tag"), ("ip27", "origint.tag"), ("ip30", "octant.tag"), ("ip32", "windo2.tag"), ("ip35", "sindows.tag")];
const BENCH_RUN: &str = "\"rundll32 setupapi,InstallHinfSection DefaultInstall 128 .\\BENCH.INF\"";

pub type Set = BTreeMap<String, Vec<u8>>;

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn sha256(b: &[u8]) -> String {
    hex(&Sha256::digest(b))
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub dest: String,
    pub source: String,
    pub installed: Vec<String>,
}

#[derive(Debug)]
pub struct Out {
    pub entry: Entry,
    pub data: Vec<u8>,
    pub sha256: String,
}

pub struct Tree {
    pub files: Vec<Out>,
    pub drivers: Vec<Table>,
    /// The tables TXTSETUP.SIF is extended from: the drivers, then the HALs and stock SCSI maps as classes computer and scsi.
    pub sif: Vec<Table>,
    pub manifest: String,
}

/// What lint reads of the user's CD: its paths, its names and services, and its TXTSETUP.SIF as text.
pub struct Cd {
    pub paths: BTreeSet<String>,
    pub names: BTreeSet<String>,
    pub services: BTreeSet<String>,
    pub sif: String,
}

impl Cd {
    pub fn new(paths: impl IntoIterator<Item = String>, sif: String) -> Cd {
        let paths: BTreeSet<String> = paths.into_iter().map(|p| p.trim_start_matches('/').to_uppercase()).collect();
        let mut names: BTreeSet<String> = paths.iter().filter(|p| p.starts_with("MIPS/")).map(|p| p.rsplit('/').next().unwrap().to_lowercase()).collect();
        for sec in ["SourceDisksFiles", "SourceDisksFiles.mips"] {
            names.extend(sif::pairs(&sif, sec).into_iter().map(|p| p.0));
        }
        let mut services: BTreeSet<String> = names.iter().filter(|n| n.ends_with(".sys") || n.ends_with(".sy_")).map(|n| n.rsplit_once('.').unwrap().0.to_string()).collect();
        for (sec, _) in sif::split_sections(&sif) {
            if let Some(sec) = sec.filter(|s| s.to_lowercase().ends_with(".load")) {
                services.extend(sif::pairs(&sif, &sec).into_iter().map(|p| p.0));
            }
        }
        Cd { paths, names, services, sif }
    }

    /// Whether a file of that name is anywhere on the CD, as itself or as its compressed `.SY_` form.
    pub fn has_name(&self, base: &str) -> bool {
        let b = base.to_lowercase();
        if self.names.contains(&b) {
            return true;
        }
        match b.rsplit_once('.') {
            Some((stem, ext)) if !ext.is_empty() => self.names.contains(&format!("{stem}.{}_", &ext[..ext.len() - 1])),
            _ => false,
        }
    }
}

fn s<'a>(d: &'a Table, k: &str) -> Option<&'a str> {
    d.get(k).and_then(|v| v.as_str())
}

fn tables(m: &Table, k: &str) -> Vec<Table> {
    m.get(k).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|t| t.as_table().cloned()).collect()).unwrap_or_default()
}

pub fn entries_of(m: &Table) -> Vec<Entry> {
    tables(m, "file")
        .iter()
        .map(|f| Entry {
            dest: s(f, "dest").unwrap_or("").to_string(),
            source: s(f, "source").unwrap_or("").to_string(),
            installed: f.get("installed").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
        })
        .collect()
}

/// The files a [[driver]] stands for: its files for each route, with `installed` on the first copy of each binary.
pub fn expand(d: &Table) -> Vec<Entry> {
    let n = s(d, "name").unwrap_or("");
    let up = n.to_uppercase();
    let routes = sif::routes(d);
    let mut out = vec![];
    let dll = sif::dll_file(d).unwrap_or_else(|| format!("{n}.dll"));
    for (key, file, where_, fin) in [("sys", format!("{up}.SYS"), "SYSTEM32/DRIVERS", format!("D:/WINNT/system32/drivers/{n}.sys")), ("dll", dll.to_uppercase(), "SYSTEM32", format!("D:/WINNT/system32/{dll}"))] {
        let Some(src) = s(d, key) else { continue };
        let mut dests = vec![];
        if routes.contains(&"text") {
            dests.push("MIPS".to_string());
        }
        if routes.contains(&"unattended") {
            dests.push(format!("{OEM}$$/{where_}"));
        }
        for (i, base) in dests.iter().enumerate() {
            out.push(Entry { dest: format!("{base}/{file}"), source: src.to_string(), installed: if i == 0 { vec![fin.clone()] } else { vec![] } });
        }
    }
    if routes.contains(&"text") {
        if let (Some(inf), Some(src)) = (s(d, "inf"), s(d, "cdinf")) {
            out.push(Entry { dest: format!("MIPS/{}", inf.to_uppercase()), source: src.to_string(), installed: vec![format!("D:/WINNT/system32/{inf}")] });
        }
    }
    {
        for f in d.get("files").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str()) {
            out.push(Entry { dest: format!("{OEM}{up}/{}", f.rsplit(['/', ':']).next().unwrap().to_uppercase()), source: f.to_string(), installed: vec![] });
        }
    }
    out
}

fn unq(v: &str) -> &str {
    v.trim().trim_matches('"')
}

/// {section: {key: value}}, names in lower case, `;` comments dropped.
pub fn parse_ini(text: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut out: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut sec: Option<String> = None;
    for line in text.lines() {
        let line = if line.trim_start().starts_with('"') { line.trim() } else { line.split(';').next().unwrap().trim() };
        if line.starts_with('[') {
            let n = line.trim_matches(|c| c == '[' || c == ']').to_lowercase();
            out.entry(n.clone()).or_default();
            sec = Some(n);
        } else if !line.is_empty() {
            if let Some(sec) = &sec {
                let (k, v) = line.split_once('=').unwrap_or((line, ""));
                out.get_mut(sec).unwrap().insert(k.trim().trim_matches('"').to_lowercase(), v.trim().to_string());
            }
        }
    }
    out
}

/// [(label, tag file)] for each [Disks] line of a parsed txtsetup.oem.
pub fn oem_disks(setup: &BTreeMap<String, BTreeMap<String, String>>) -> Vec<(String, String)> {
    setup.get("disks").into_iter().flat_map(|d| d.values()).map(|v| {
        let parts: Vec<&str> = v.split(',').map(|x| x.trim()).collect();
        (unq(parts[0]).to_string(), parts.get(1).map(|t| t.trim_start_matches('\\').to_string()).unwrap_or_default())
    }).collect()
}

/// The manifest's files with the OEM disk's tag file added to TEXTMODE, as a driver floppy carries it at its root; and the tag's text.
pub fn with_tag(set: &Set, files: &[Entry]) -> (Vec<Entry>, Option<String>) {
    let mut files = files.to_vec();
    let Some(oem) = files.iter().find(|f| f.dest == format!("{TEXTMODE}TXTSETUP.OEM")).and_then(|f| set.get(&f.source)) else { return (files, None) };
    let disks = oem_disks(&parse_ini(&sif::latin1(oem)));
    if disks.len() != 1 || disks[0].1.is_empty() {
        return (files, None);
    }
    let dest = format!("{TEXTMODE}{}", disks[0].1.to_uppercase());
    if files.iter().any(|f| f.dest == dest) {
        return (files, None);
    }
    files.push(Entry { dest, source: "tag:oem".into(), installed: vec![] });
    (files, Some(format!("{}\r\n", disks[0].0)))
}

/// The files with BENCH.INF and FACTS.BAT added, and CMDLINES.TXT's text with the line that runs BENCH.INF after its last command.
pub fn with_bench(set: &Set, files: &[Entry]) -> Result<(Vec<Entry>, String), String> {
    let mut files = files.to_vec();
    let cmd = files.iter().position(|f| f.dest == format!("{OEM}CMDLINES.TXT"));
    let text = match cmd {
        Some(i) => sif::latin1(set.get(&files[i].source).ok_or("CMDLINES.TXT is not in the answer set")?),
        None => "[Commands]\n".to_string(),
    };
    let sections: Vec<String> = text.lines().map(|l| l.trim().to_lowercase()).filter(|l| l.starts_with('[')).collect();
    if sections != ["[commands]"] {
        return Err(format!("--bench extends a CMDLINES.TXT that is one [Commands] section, not {sections:?}"));
    }
    if text.to_lowercase().contains("bench.inf") {
        return Err("--bench: CMDLINES.TXT already runs a BENCH.INF".into());
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let text = format!("{}{eol}{BENCH_RUN}{eol}", text.trim_end_matches(['\r', '\n']));
    match cmd {
        Some(i) => files[i].source = "bench:cmdlines.txt".into(),
        None => files.push(Entry { dest: format!("{OEM}CMDLINES.TXT"), source: "bench:cmdlines.txt".into(), installed: vec![] }),
    }
    files.push(Entry { dest: format!("{OEM}BENCH.INF"), source: "bench:bench.inf".into(), installed: vec![] });
    files.push(Entry { dest: format!("{OEM}$$/FACTS.BAT"), source: "bench:facts.bat".into(), installed: vec!["D:/WINNT/FACTS.BAT".into()] });
    Ok((files, text))
}

fn short(part: &str) -> bool {
    let (name, ext) = part.split_once('.').unwrap_or((part, ""));
    !name.is_empty() && name.len() <= 8 && ext.len() <= 3 && !ext.contains('.')
}

fn name_ok(n: &str) -> bool {
    (1..=8).contains(&n.len()) && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn lint_driver(d: &Table) -> Vec<String> {
    let n = s(d, "name").unwrap_or("?");
    let mut bad = vec![];
    let stock = s(d, "stock").is_some();
    let need: &[&str] = if stock { &["name", "class", "routes", "identifier", "pointer_identifier", "pointer_key"] } else { &["name", "class", "sys", "routes", "type", "start", "group"] };
    bad.extend(need.iter().filter(|k| !d.contains_key(**k)).map(|k| format!("driver {n}: {k} is missing")));
    if s(d, "name").is_some_and(|x| !name_ok(x)) {
        bad.push(format!("driver {n}: the name is the service and file name, so 1 to 8 lower-case letters, digits or _"));
    }
    for r in sif::routes(d) {
        if r != "text" && r != "unattended" {
            bad.push(format!("driver {n}: route {r:?} is not text or unattended"));
        }
    }
    if sif::routes(d).contains(&"text") && !stock {
        match s(d, "class") {
            Some("keyboard") => bad.extend(["identifier", "pointer_identifier", "pointer_key", "description", "pointer_description"].iter().filter(|k| s(d, k).is_none_or(str::is_empty)).map(|k| format!("driver {n}: a text-mode keyboard driver needs {k}"))),
            Some(c @ ("display" | "scsi")) => bad.extend(["identifier", "description"].iter().filter(|k| s(d, k).is_none_or(str::is_empty)).map(|k| format!("driver {n}: a text-mode {c} driver needs {k}"))),
            Some("net") => {
                bad.extend(["inf", "cdinf"].iter().filter(|k| s(d, k).is_none_or(str::is_empty)).map(|k| format!("driver {n}: a text-mode net driver needs {k}")));
                if s(d, "inf").is_some_and(|i| !(i.len() == 12 && i.starts_with("oemnad") && i.ends_with(".inf"))) {
                    bad.push(format!("driver {n}: inf is the adapter script's name on the CD, oemnadXX.inf"));
                }
                if s(d, "cdinf").is_some_and(|i| !i.starts_with("drv:")) {
                    bad.push(format!("driver {n}: cdinf is a file under drivers/, so drv:PATH"));
                }
            }
            c => bad.push(format!("driver {n}: class {c:?} has no text-mode entry here (only keyboard, display, net, scsi)")),
        }
    }
    for k in ["sys", "dll"] {
        if s(d, k).is_some_and(|v| !v.starts_with("build:")) {
            bad.push(format!("driver {n}: {k} is a binary, so build:NAME"));
        }
    }
    bad
}

/// Problems that would put a Microsoft file at risk or make the tree unbuildable: names, duplicates, collisions with the CD, identifiers the retail file already uses.
pub fn lint(set: &Set, manifest: &Table, files: &[Entry], cd: Option<&Cd>) -> Vec<String> {
    let drivers = tables(manifest, "driver");
    let mut bad = vec![];
    if manifest.contains_key("legacy_standins") {
        bad.push("legacy_standins is gone; Microsoft's files are not replaced".to_string());
    }
    let names: Vec<&str> = drivers.iter().filter_map(|d| s(d, "name")).collect();
    for n in names.iter().collect::<BTreeSet<_>>() {
        if names.iter().filter(|x| x == &n).count() > 1 {
            bad.push(format!("driver {n} is listed twice"));
        }
    }
    let mut sound = vec![];
    for d in &drivers {
        let p = lint_driver(d);
        if p.is_empty() && sif::routes(d).contains(&"text") {
            sound.push(d.clone());
        }
        bad.extend(p);
    }
    let all: Vec<Entry> = files.iter().cloned().chain(drivers.iter().flat_map(expand)).collect();
    let mut dests: BTreeMap<&str, &Entry> = BTreeMap::new();
    for f in &all {
        let d = f.dest.as_str();
        if dests.insert(d, f).is_some() {
            bad.push(format!("{d} is listed twice"));
        }
        if d != d.to_uppercase() {
            bad.push(format!("{d} is not upper case"));
        }
        if !d.split('/').all(|p| p == "$$" || short(&p.replace('$', ""))) {
            bad.push(format!("{d} has a name that is not 8.3"));
        }
        if d.len() > 64 {
            bad.push(format!("{d} is {} characters; the DOS first phase takes 64", d.len()));
        }
        let src = f.source.as_str();
        if src.starts_with("drv:") {
            if crate::embedded::get(&format!("drivers/{}", &src[4..])).is_none() {
                bad.push(format!("{d}: source {src} is not a file under drivers/"));
            }
        } else if !(src.starts_with("build:") || src.starts_with("bench:") || src.starts_with("tag:") || set.contains_key(src)) {
            bad.push(format!("{d}: source {src} is not in the answer set"));
        }
    }
    if let Some(cd) = cd {
        for (d, _) in &dests {
            if *d == SIF_DEST {
                continue;
            }
            if cd.paths.contains(&d.to_uppercase()) {
                bad.push(format!("{d} is a file on the CD; Microsoft's files are not replaced (only {SIF_DEST} is extended)"));
            } else if cd.has_name(d.rsplit('/').next().unwrap()) {
                bad.push(format!("{d} has the name of a Microsoft file on the CD"));
            }
        }
        for d in &drivers {
            let n = s(d, "name").unwrap_or("");
            match s(d, "stock") {
                Some(st) if !cd.services.contains(st) => bad.push(format!("driver {n}: the stock service {st} is not on the CD")),
                None if cd.services.contains(n) => bad.push(format!("driver {n}: the service name is Microsoft's")),
                _ => {}
            }
        }
        if !cd.sif.is_empty() {
            bad.extend(sif::retail_collisions(&cd.sif, &sound).into_iter().map(|p| format!("identifier: {p}")));
        }
    }
    if dests.contains_key(SIF_DEST) && drivers.iter().any(|d| sif::routes(d).contains(&"text")) {
        bad.push(format!("{SIF_DEST} is listed, and it is built from the [[driver]] tables"));
    }
    let oem_ok = dests.contains_key("MIPS/WINNT.SIF") && dests.contains_key(format!("{TEXTMODE}TXTSETUP.OEM").as_str());
    if !oem_ok {
        bad.push("the manifest needs MIPS/WINNT.SIF and $OEM$/TEXTMODE/TXTSETUP.OEM".into());
    }
    bad
}

pub fn check_disks(set: &Set, files: &[Entry], family: &str) -> Vec<String> {
    let Some(oem) = files.iter().find(|f| f.dest == format!("{TEXTMODE}TXTSETUP.OEM")).and_then(|f| set.get(&f.source)) else { return vec![] };
    let disks = oem_disks(&parse_ini(&sif::latin1(oem)));
    if disks.len() != 1 {
        return vec![format!("txtsetup.oem: [Disks] has {} disks; there is one OEM disk per family", disks.len())];
    }
    let (label, tag) = &disks[0];
    let mut bad = vec![];
    if label != OEM_DISK_LABEL {
        bad.push(format!("txtsetup.oem: the disk is labelled {label:?}, not {OEM_DISK_LABEL:?}"));
    }
    if let Some((_, want)) = FAMILY_TAGS.iter().find(|(f, _)| *f == family) {
        if !tag.eq_ignore_ascii_case(want) {
            bad.push(format!("txtsetup.oem: the tag file is {tag:?}, not the {family} family's {want:?}"));
        }
    }
    bad
}

/// The build names an answer set asks for, `hal` included.
pub fn needed_builds(manifest: &Table, files: &[Entry]) -> Vec<String> {
    let mut v: BTreeSet<String> = BTreeSet::new();
    for f in files.iter().cloned().chain(tables(manifest, "driver").iter().flat_map(expand)) {
        if let Some(n) = f.source.strip_prefix("build:") {
            v.insert(n.to_string());
        }
    }
    // a blank disk's CD also carries the HAL and storage miniport its TXTSETUP.SIF names
    for t in tables(manifest, "hal").iter().chain(tables(manifest, "scsimap").iter()) {
        v.extend(["source", "sys"].iter().filter_map(|k| s(t, k)).filter_map(|x| x.strip_prefix("build:")).map(String::from));
    }
    v.into_iter().collect()
}

/// build:NAME to a path: `hal` is DIR/hals/PORT.dll, else the one file called NAME under DIR/drivers, hals or tests.
pub fn resolve_build(dir: &Path, port: &str, name: &str) -> Result<std::path::PathBuf, String> {
    if name == "hal" {
        let p = dir.join("hals").join(format!("{port}.dll"));
        return if p.is_file() { Ok(p) } else { Err(format!("hals/{port}.dll")) };
    }
    let hits: Vec<_> = ["drivers", "hals", "tests"].iter().map(|sub| dir.join(sub).join(name)).filter(|p| p.is_file()).collect();
    match hits.len() {
        1 => Ok(hits.into_iter().next().unwrap()),
        0 => Err(name.to_string()),
        _ => Err(format!("{name} is in more than one of drivers, hals and tests")),
    }
}

pub struct Options<'a> {
    pub set: &'a Set,
    pub drivers_dir: &'a Path,
    pub port: &'a str,
    pub bench: bool,
    /// Setup is answered at the keyboard (a blank disk, or --attended): TXTSETUP.SIF names the HAL, since no answer file does.
    pub interactive: bool,
}

pub fn manifest(set: &Set) -> Result<Table, String> {
    let text = std::str::from_utf8(set.get("manifest.toml").ok_or("the answer set has no manifest.toml")?).map_err(|e| format!("manifest.toml: {e}"))?;
    toml::from_str(text).map_err(|e| format!("manifest.toml: {e}"))
}

/// DATA without the lines that name WORD, in any case.
fn without_line(data: &[u8], word: &str) -> Vec<u8> {
    let word = word.to_uppercase();
    data.split_inclusive(|&b| b == b'\n').filter(|l| !String::from_utf8_lossy(l).to_uppercase().contains(&word)).flatten().copied().collect()
}

/// `netoemdh.inf`'s `[PCI]` section, `option = configuration ID` (device in the high half), from the net drivers' `pci = "vendor:device"`.
fn detect_hints(drivers: &[Table]) -> Result<Option<String>, String> {
    let mut lines = String::new();
    for d in drivers.iter().filter(|d| s(d, "class") == Some("net")) {
        let Some(id) = s(d, "pci") else { continue };
        let n = s(d, "name").unwrap_or("?");
        let hex = |x: &str| u16::from_str_radix(x, 16).ok().filter(|_| x.len() == 4);
        let Some((Some(vendor), Some(device))) = id.split_once(':').map(|(v, d)| (hex(v), hex(d))) else {
            return Err(format!("driver {n}: pci is vendor:device in hex, not {id:?}"));
        };
        lines.push_str(&format!("{n} = 0x{device:04x}{vendor:04x}\r\n"));
    }
    Ok((!lines.is_empty()).then(|| format!("[PCI]\r\n{lines}")))
}

/// An adapter script as the CD carries it: its one source disk is the Windows NT CD itself, which Setup finds by `cdrom_w.40` as it does Microsoft's own
/// OEMNAD scripts, instead of asking for the driver disk its Have Disk form names.
fn cd_media(data: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    let mut inside = false;
    let mut done = false;
    for l in data.split_inclusive(|&b| b == b'\n') {
        let t = String::from_utf8_lossy(l);
        let t = t.trim();
        if t.starts_with('[') {
            inside = t.eq_ignore_ascii_case("[Source Media Descriptions]");
        } else if inside && !done && !t.is_empty() && !t.starts_with(';') {
            let eol: &[u8] = if l.ends_with(b"\r\n") { b"\r\n" } else { b"\n" };
            out.extend_from_slice(b"    1 = \"Windows NT Workstation CD-ROM\" , TAGFILE = cdrom_w.40");
            out.extend_from_slice(eol);
            done = true;
            continue;
        }
        out.extend_from_slice(l);
    }
    out
}

/// An adapter script whose default bus is the one the family's machines have the chip on: the attended CD has no answer to set it.
fn on_bus(data: &[u8], bus: i64) -> Vec<u8> {
    sif::unlatin1(&sif::latin1(data).split_inclusive('\n').map(|l| if l.starts_with("BusNumberDefault") { l.replace('0', &bus.to_string()) } else { l.to_string() }).collect::<String>())
}

/// Assembles the tree: lints, then reads every source and hashes it.
pub fn build(o: &Options, cd: &Cd) -> Result<Tree, String> {
    let manifest = manifest(o.set)?;
    let mut files = entries_of(&manifest);
    let mut cmdlines = None;
    if o.bench {
        let (f, c) = with_bench(o.set, &files)?;
        files = f;
        cmdlines = Some(c);
    }
    let (files, tag) = with_tag(o.set, &files);
    let mut bad = lint(o.set, &manifest, &files, Some(cd));
    bad.extend(check_disks(o.set, &files, o.port));
    if !bad.is_empty() {
        return Err(bad.join("\n"));
    }
    let drivers = tables(&manifest, "driver");
    // a family with a processor-count choice (`detect_hal`) lets Setup find its HAL and kernel from the firmware's identifier on either kind of CD
    let detect = o.interactive || manifest.get("detect_hal").and_then(|v| v.as_bool()) == Some(true);
    let hals = if detect { tables(&manifest, "hal") } else { vec![] };
    let mut sif_tables = drivers.clone();
    for (key, class) in [("hal", "computer"), ("scsimap", "scsi")].into_iter().filter(|(k, _)| detect || *k == "scsimap") {
        for mut t in tables(&manifest, key) {
            t.insert("class".into(), Value::String(class.into()));
            t.insert("routes".into(), Value::Array(vec![Value::String("text".into())]));
            sif_tables.push(t);
        }
    }
    let scsis = tables(&manifest, "scsimap");
    // the UP and MP computers of a family share one HAL file
    let mut hal_files: Vec<Entry> = vec![];
    for h in &hals {
        let (Some(file), Some(source)) = (s(h, "file"), s(h, "source")) else { continue };
        let dest = format!("MIPS/{}", file.to_uppercase());
        let installed: Vec<String> = h.get("installed").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
        match hal_files.iter_mut().find(|e| e.dest == dest) {
            Some(e) => {
                for i in installed {
                    if !e.installed.contains(&i) {
                        e.installed.push(i);
                    }
                }
            }
            None => hal_files.push(Entry { dest, source: source.to_string(), installed }),
        }
    }
    let scsi_files = scsis.iter().filter_map(|t| Some(Entry { dest: format!("MIPS/{}.SYS", s(t, "name")?.to_uppercase()), source: s(t, "sys")?.to_string(), installed: vec![] }));
    let hints = detect_hints(&drivers)?;
    let hint_file = hints.is_some().then(|| Entry { dest: format!("MIPS/{}", sif::DETECT_HINTS.to_uppercase()), source: "gen:netoemdh".to_string(), installed: vec!["D:/WINNT/inf/netoemdh.inf".to_string()] });
    let all: Vec<Entry> = files.iter().cloned().chain(drivers.iter().flat_map(expand)).chain(hal_files.into_iter()).chain(scsi_files).chain(hint_file).collect();
    let mut lines = vec!["# written by sgimkiso: the files this tree holds, from the answer set and the build, with their SHA-256\n".to_string()];
    for d in &drivers {
        lines.push(format!("\n[[driver]]\n{}", d.iter().map(|(k, v)| format!("{k} = {v}\n")).collect::<String>()));
    }
    for t in sif_tables.iter().skip(drivers.len()) {
        let key = if s(t, "class") == Some("computer") { "hal" } else { "scsimap" };
        lines.push(format!("\n[[{key}]]\n{}", t.iter().filter(|(k, _)| *k != "class" && *k != "routes").map(|(k, v)| format!("{k} = {v}\n")).collect::<String>()));
    }
    for d in drivers.iter().filter(|d| s(d, "stock").is_none()) {
        lines.push(format!("\n[[service]]\nname = {}\nstart = {}\ntype = {}\ngroup = {}\n", d["name"], d["start"], d["type"], d["group"]));
    }
    let mut out = vec![];
    for e in all {
        // an attended install logs nobody on: the autologon is for the unattended one
        if o.interactive && e.dest == format!("{OEM}AUTOLOGN.INF") {
            continue;
        }
        let src = e.source.as_str();
        let data: Vec<u8> = if let Some(n) = src.strip_prefix("build:") {
            let p = resolve_build(o.drivers_dir, o.port, n).map_err(|m| format!("{} needs {m} under {}", e.dest, o.drivers_dir.display()))?;
            std::fs::read(&p).map_err(|x| format!("{}: {x}", p.display()))?
        } else if let Some(n) = src.strip_prefix("drv:") {
            crate::embedded::get(&format!("drivers/{n}")).ok_or(format!("{} is missing", src))?.to_vec()
        } else if src == "bench:bench.inf" || src == "bench:facts.bat" {
            crate::embedded::get(&format!("bench/{}", &src[6..])).ok_or(format!("{src} is missing"))?.to_vec()
        } else if src == "bench:cmdlines.txt" {
            sif::unlatin1(cmdlines.as_ref().unwrap())
        } else if src == "gen:netoemdh" {
            sif::unlatin1(hints.as_ref().unwrap())
        } else if src == "tag:oem" {
            sif::unlatin1(tag.as_ref().unwrap())
        } else {
            o.set.get(src).ok_or(format!("{src} is missing"))?.clone()
        };
        let data = if o.interactive && e.dest == format!("{OEM}CMDLINES.TXT") { without_line(&data, "AUTOLOGN.INF") } else { data };
        // NT keeps a service's DefaultSettings over the answer file's [Display]; only an attended install, with no answer file, needs them
        let data = if !o.interactive && e.dest == format!("{TEXTMODE}TXTSETUP.OEM") { without_line(&data, "DefaultSettings.") } else { data };
        let data = if e.dest.starts_with("MIPS/OEMNAD") && e.dest.ends_with(".INF") { cd_media(&data) } else { data };
        let bus = drivers.iter().find(|d| s(d, "inf").is_some_and(|i| e.dest.eq_ignore_ascii_case(&format!("MIPS/{i}")))).and_then(|d| d.get("bus")?.as_integer());
        let data = if let Some(bus) = bus { on_bus(&data, bus) } else { data };
        let sha = sha256(&data);
        let inst = if e.installed.is_empty() { String::new() } else { format!("installed = {}\n", Value::Array(e.installed.iter().map(|x| Value::String(x.clone())).collect())) };
        lines.push(format!("\n[[file]]\ndest = \"{}\"\nsource = \"{}\"\nsha256 = \"{sha}\"\n{inst}", e.dest, e.source));
        out.push(Out { entry: e, data, sha256: sha });
    }
    Ok(Tree { files: out, drivers, sif: sif_tables, manifest: lines.concat() })
}

/// Problems with OVERLAY (path -> sha256 of every file) as the user's CD plus the manifest's files. Every Microsoft file is as on the CD, except TXTSETUP.SIF,
/// which is the CD's lines plus the manifest's drivers' lines, and the files EDITS names (checked by `cdedit::verify`); nothing is added that the manifest, EXTRA or EDITS does not list.
pub fn verify(tree: &Tree, before: &BTreeMap<String, String>, after: &BTreeMap<String, String>, old_sif: &[u8], new_sif: &[u8], extra: &[String], edits: &Edits) -> Vec<String> {
    let ours: BTreeMap<&str, &Out> = tree.files.iter().map(|f| (f.entry.dest.as_str(), f)).collect();
    let mut bad = vec![];
    for p in before.keys().filter(|p| !after.contains_key(*p) && !edits.remove.contains(p)) {
        bad.push(format!("{p} is on the CD and not in the output"));
    }
    for p in after.keys().filter(|p| !before.contains_key(*p) && !ours.contains_key(p.as_str()) && !extra.iter().any(|e| e == *p) && !edits.add.iter().any(|a| a.0 == **p)) {
        bad.push(format!("{p} was added and is not in the manifest"));
    }
    for (p, h) in before {
        if after.get(p).is_some_and(|a| a != h) && !ours.contains_key(p.as_str()) && p != SIF_DEST && !edits.replace.iter().any(|r| r.0 == *p) {
            bad.push(format!("{p} is a Microsoft file and differs from the CD's"));
        }
    }
    for (d, f) in &ours {
        if before.contains_key(*d) && *d != SIF_DEST {
            bad.push(format!("{d} is on the CD; Microsoft's files are not replaced"));
        }
        match after.get(*d) {
            None => bad.push(format!("{d} is missing from the output")),
            Some(h) if *h != f.sha256 => bad.push(format!("{d} on the output differs from the manifest's hash")),
            _ => {}
        }
    }
    if !sif::added_only(old_sif, new_sif) {
        bad.push(format!("{SIF_DEST} differs from the CD's by more than inserted lines"));
    } else {
        match sif::extended(old_sif, &tree.sif) {
            Ok(want) if sif::unlatin1(&crate::cdedit::mark(&sif::latin1(old_sif), &sif::latin1(&want))) != new_sif => bad.push(format!("{SIF_DEST} is not the CD's file plus exactly the manifest's driver lines")),
            Err(e) => bad.push(format!("{SIF_DEST}: {e}")),
            _ => {}
        }
    }
    bad
}
