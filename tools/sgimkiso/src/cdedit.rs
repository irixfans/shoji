//! What SGI's own NT 4.0 CD for the Visual Workstation changed in Microsoft's Setup files, done to the user's CD for our drivers: file lines in LAYOUT.INF and DOSNET.INF,
//! our display adapters in DISPLAY.INF (as a plain file, the cabinet DISPLAY.IN_ gone), and our services with their display `Device0` keys in the SYSTEM hive template.
//! TXTSETUP.SIF is edited by `sif`. Everything added is marked `; sgimkiso`; every original line, key and value stays.
use crate::hive::{Hive, Key, Val};
use crate::oem::{Out, Set, Tree};
use crate::{cab, sif};
use std::collections::BTreeSet;
use toml::Table;

pub const LAYOUT: &str = "MIPS/LAYOUT.INF";
pub const DOSNET: &str = "MIPS/DOSNET.INF";
pub const SYSTEM: &str = "MIPS/SYSTEM";
pub const DISPLAY_CAB: &str = "MIPS/DISPLAY.IN_";
pub const DISPLAY_INF: &str = "MIPS/DISPLAY.INF";
pub const SERVICES: &str = "ControlSet001\\Services";
const MARK: &str = "; sgimkiso: added for the SGI CD";

/// The files the CD edits take from the user's CD.
pub const INPUTS: [&str; 4] = [LAYOUT, DOSNET, SYSTEM, DISPLAY_CAB];

#[derive(Default)]
pub struct Edits {
    pub replace: Vec<(String, Vec<u8>)>,
    pub remove: Vec<String>,
    pub add: Vec<(String, Vec<u8>)>,
    /// The keys added to the SYSTEM hive, as lower-case paths.
    pub keys: Vec<String>,
}

fn s<'a>(d: &'a Table, k: &str) -> Option<&'a str> {
    d.get(k).and_then(|v| v.as_str())
}

/// TEXT with a comment line before each run of lines NEW has that OLD does not.
pub fn mark(old: &str, new: &str) -> String {
    let eol = if new.contains("\r\n") { "\r\n" } else { "\n" };
    let o: Vec<&str> = old.split(eol).collect();
    let mut i = 0;
    let mut out: Vec<&str> = vec![];
    let mut in_run = false;
    let lines: Vec<&str> = new.split(eol).collect();
    for (n, l) in lines.iter().enumerate() {
        if i < o.len() && *l == o[i] {
            i += 1;
            in_run = false;
        } else {
            // the closing ^Z of a file stays last
            let tail_mark = n + 1 == lines.len() && *l == "\x1a";
            if !in_run && !tail_mark {
                out.push(MARK);
            }
            in_run = true;
        }
        out.push(l);
    }
    out.join(eol)
}

/// Adds LINES after the last entry of the last `[SECTION]` of an INF file.
fn append_last(text: &str, section: &str, lines: &[String]) -> Result<String, String> {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut v: Vec<&str> = text.split(eol).collect();
    let at = v.iter().rposition(|l| sif::section(l).is_some_and(|n| n.eq_ignore_ascii_case(section))).ok_or(format!("no [{section}]"))?;
    let end = (at + 1..v.len()).find(|&j| sif::section(v[j]).is_some()).unwrap_or(v.len());
    let last = (at + 1..end).rev().find(|&j| !v[j].trim().is_empty() && v[j].trim() != "\x1a" && !v[j].trim_start().starts_with(';')).unwrap_or(at);
    let tail = v.split_off(last + 1);
    v.extend(lines.iter().map(String::as_str));
    v.extend(tail);
    Ok(v.join(eol))
}

/// The size field filled in on a TXTSETUP `[SourceDisksFiles]` line, which LAYOUT.INF carries and TXTSETUP.SIF leaves empty.
fn with_size(line: &str, size: usize) -> String {
    let (k, v) = line.split_once('=').unwrap_or((line, ""));
    let mut f: Vec<&str> = v.trim().split(',').collect();
    let size = size.to_string();
    if f.len() > 2 {
        f[2] = &size;
    }
    format!("{} = {}", k.trim_end(), f.join(","))
}

fn our_file<'a>(files: &'a [Out], name: &str) -> Result<&'a Out, String> {
    let want = format!("MIPS/{}", name.to_uppercase());
    files.iter().find(|f| f.entry.dest == want).ok_or(format!("{name} is in TXTSETUP.SIF's file list and not among the files on the CD"))
}

/// The `Config.NAME` lines of a txtsetup.oem as (key, value name, type, data): the registry values the OEM disk would write.
fn config_values(oem: &str, name: &str) -> Result<Vec<(String, String, String, String)>, String> {
    let mut out = vec![];
    let mut inside = false;
    for l in oem.lines() {
        let t = l.trim();
        if let Some(n) = sif::section(t) {
            inside = n.eq_ignore_ascii_case(&format!("Config.{name}"));
        } else if inside && !t.starts_with(';') {
            let Some((k, v)) = t.split_once('=') else { continue };
            if !k.trim().eq_ignore_ascii_case("value") {
                continue;
            }
            let f: Vec<&str> = v.split(',').map(|x| x.trim().trim_matches('"')).collect();
            let [key, val, typ, data] = f[..] else { return Err(format!("[Config.{name}]: {t:?} is not key, name, type, data")) };
            out.push((key.into(), val.into(), typ.into(), data.into()));
        }
    }
    Ok(out)
}

fn value(typ: &str, data: &str) -> Result<Val, String> {
    match typ {
        "REG_DWORD" => u32::from_str_radix(data, 16).map(Val::Dword).map_err(|_| format!("REG_DWORD {data:?} is not hexadecimal")),
        "REG_SZ" => Ok(Val::Sz(data.into())),
        "REG_MULTI_SZ" => Ok(Val::MultiSz(vec![data.into()])),
        t => Err(format!("a {t} value is not written to the hive")),
    }
}

/// A display driver's service key for the SYSTEM template, with its `Device0`: the values its OEM disk's `Config` lines carry, which is what the template of Microsoft's own display drivers holds.
fn service(d: &Table, oem: &str) -> Result<Key, String> {
    let n = s(d, "name").unwrap_or("");
    let num = |k: &str| d.get(k).and_then(|v| v.as_integer()).map(|v| Val::Dword(v as u32)).ok_or(format!("driver {n}: {k} is missing"));
    let mut values: Vec<(String, Val)> = vec![("Type".into(), num("type")?), ("Start".into(), num("start")?), ("ErrorControl".into(), Val::Dword(0)), ("Group".into(), Val::Sz(s(d, "group").unwrap_or("Video").into()))];
    let mut dev = vec![];
    for (key, name, typ, data) in config_values(oem, &n.to_uppercase())? {
        let v = value(&typ, &data)?;
        match key.as_str() {
            "Device0" => dev.push((name, v)),
            "" => values.push((name, v)),
            k => return Err(format!("[Config.{}]: key {k:?} is not Device0 or the service itself", n.to_uppercase())),
        }
    }
    if !dev.iter().any(|(k, _)| k == "InstalledDisplayDrivers") {
        return Err(format!("driver {n}: [Config.{}] has no Device0 InstalledDisplayDrivers", n.to_uppercase()));
    }
    Ok(Key { name: n.into(), values, children: vec![Key { name: "Device0".into(), values: dev, children: vec![] }] })
}

fn displays(tree: &Tree) -> Vec<&Table> {
    tree.drivers.iter().filter(|d| s(d, "class") == Some("display") && sif::routes(d).contains(&"text")).collect()
}

/// The sections DISPLAY.INF gets for each display adapter of ours: the manufacturer's list, the file lists and destinations, the service and its `Device0` software settings.
fn display_add(tree: &Tree) -> sif::Add {
    let mut add: sif::Add = vec![];
    let any = !displays(tree).is_empty();
    let mut put = |sec: &str, line: String| match add.iter_mut().find(|(s, _)| s == sec) {
        Some((_, v)) => v.push(line),
        None => add.push((sec.to_string(), vec![line])),
    };
    for d in displays(tree) {
        let n = s(d, "name").unwrap_or("");
        let dll = sif::dll_file(d);
        put("DestinationDirs", format!("{n}.Miniport = 12"));
        put("DestinationDirs", format!("{n}.Display = 11"));
        put("SGI.Mfg", format!(" %SGI% {} = {n}", s(d, "description").unwrap_or(n)));
        put(n, format!("CopyFiles={n}.Miniport, {n}.Display"));
        put(&format!("{n}.SoftwareSettings"), format!("AddReg = {n}_SoftwareDeviceSettings"));
        put(&format!("{n}_SoftwareDeviceSettings"), format!("HKR,, InstalledDisplayDrivers, %REG_MULTI_SZ%, {}", dll.as_deref().map(|f| f.trim_end_matches(".dll")).unwrap_or(n)));
        put(&format!("{n}_SoftwareDeviceSettings"), "HKR,, VgaCompatible, %REG_DWORD%, 0".into());
        put(&format!("{n}.Services"), format!("AddService = {n}, 0x00000002, {n}_Generic_Service_Inst, {n}_EventLog_Inst"));
        put(&format!("{n}_EventLog_Inst"), format!("AddReg = {n}_EventLog_AddReg"));
        put(&format!("{n}_EventLog_AddReg"), format!("HKR,,EventMessageFile,0x00020000,\"%SystemRoot%\\System32\\IoLogMsg.dll;%SystemRoot%\\System32\\drivers\\{n}.sys\""));
        put(&format!("{n}_EventLog_AddReg"), "HKR,,TypesSupported,0x00010001,7".into());
        for l in ["ServiceType    = 1", "StartType      = 1", "ErrorControl   = 0", "LoadOrderGroup = Video"] {
            put(&format!("{n}_Generic_Service_Inst"), l.into());
        }
        put(&format!("{n}_Generic_Service_Inst"), format!("ServiceBinary  = %12%\\{n}.sys"));
        put(&format!("{n}.Miniport"), format!("{n}.sys"));
        if let Some(dll) = dll {
            put(&format!("{n}.Display"), dll);
        }
    }
    if any {
        put("Manufacturer", "%SGI% = SGI.Mfg".into());
        put("Strings", "SGI = \"Silicon Graphics\"".into());
    }
    add
}

/// The edits for TREE's files on the user's CD: READ gives a file's bytes by path (INPUTS), SIF_TEXT is the CD's TXTSETUP.SIF, SET the answer set.
pub fn build(read: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>, tree: &Tree, set: &Set, sif_text: &str) -> Result<Edits, String> {
    let mut e = Edits::default();
    let mut text = |p: &str| -> Result<String, String> { Ok(sif::latin1(&read(p)?)) };
    // the files TXTSETUP.SIF now copies, with their sizes, as LAYOUT.INF and DOSNET.INF list them
    let adds = sif::driver_lines(&tree.sif, sif_text)?;
    let listed: Vec<String> = adds.iter().filter(|(sec, _)| sec == "SourceDisksFiles.mips").flat_map(|(_, v)| v.iter().cloned()).collect();
    let mut layout = vec![];
    let mut dosnet = vec![];
    for l in &listed {
        let name = l.split('=').next().unwrap().trim();
        layout.push(with_size(l, our_file(&tree.files, name)?.data.len()));
        dosnet.push(format!("d1,{name}"));
    }
    if !listed.is_empty() {
        let l = text(LAYOUT)?;
        let new = sif::extend(&l, &vec![("SourceDisksFiles.mips".to_string(), layout)])?;
        e.replace.push((LAYOUT.into(), sif::unlatin1(&mark(&l, &new))));
        let d = text(DOSNET)?;
        let new = append_last(&d, "Files", &dosnet)?;
        e.replace.push((DOSNET.into(), sif::unlatin1(&mark(&d, &new))));
    }
    let oem = tree.files.iter().find(|f| f.entry.dest == "$OEM$/TEXTMODE/TXTSETUP.OEM").map(|f| sif::latin1(&f.data)).or_else(|| set.get("txtsetup.oem").map(|b| sif::latin1(b))).unwrap_or_default();
    let drivers = displays(tree);
    if !drivers.is_empty() {
        let cab = read(DISPLAY_CAB)?;
        let mut files = cab::expand(&cab).map_err(|m| format!("{DISPLAY_CAB}: {m}"))?;
        if files.len() != 1 || !files[0].0.eq_ignore_ascii_case("display.inf") {
            return Err(format!("{DISPLAY_CAB} holds {:?}, not display.inf", files.iter().map(|f| &f.0).collect::<Vec<_>>()));
        }
        let old = sif::latin1(&files.remove(0).1);
        let new = sif::extend(&old, &display_add(tree))?;
        e.remove.push(DISPLAY_CAB.into());
        e.add.push((DISPLAY_INF.into(), sif::unlatin1(&mark(&old, &new))));
        let mut hive = Hive::open(read(SYSTEM)?).map_err(|m| format!("{SYSTEM}: {m}"))?;
        let bad = hive.check();
        if !bad.is_empty() {
            return Err(format!("{SYSTEM} is not a hive this tool can extend: {}", bad.join("; ")));
        }
        let keys = drivers.iter().map(|d| service(d, &oem)).collect::<Result<Vec<_>, _>>()?;
        hive.add_keys(SERVICES, &keys)?;
        for k in &keys {
            e.keys.push(format!("\\{}\\{}", SERVICES.to_lowercase(), k.name.to_lowercase()));
            e.keys.push(format!("\\{}\\{}\\device0", SERVICES.to_lowercase(), k.name.to_lowercase()));
        }
        e.replace.push((SYSTEM.into(), hive.bytes().to_vec()));
    }
    Ok(e)
}

/// Problems with the edited files against the CD's: text files are the CD's lines plus added ones, the hive holds every key and value of the CD's and only the keys named, and DISPLAY.INF holds the CD's cabinet text.
pub fn verify(read_old: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>, read_new: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>, e: &Edits) -> Vec<String> {
    let mut bad = vec![];
    let mut run = |label: &str, r: Result<Vec<String>, String>| match r {
        Ok(v) => bad.extend(v.into_iter().map(|m| format!("{label}: {m}"))),
        Err(m) => bad.push(format!("{label}: {m}")),
    };
    for (p, _) in &e.replace {
        if p == SYSTEM {
            run(p, (|| {
                let (old, new) = (Hive::open(read_old(p)?)?, Hive::open(read_new(p)?)?);
                let mut out = new.check();
                let (od, nd) = (old.dump()?, new.dump()?);
                for (k, vals) in &od {
                    match nd.get(k) {
                        None => out.push(format!("the CD's key {k} is gone")),
                        Some(n) => out.extend(vals.iter().filter(|(vn, v)| n.get(*vn) != Some(v)).map(|(vn, _)| format!("the CD's value {vn} of {k} changed"))),
                    }
                }
                let added: BTreeSet<&String> = nd.keys().filter(|k| !od.contains_key(*k)).collect();
                let want: BTreeSet<&String> = e.keys.iter().collect();
                if added != want {
                    out.push(format!("the added keys are {added:?}, not the {want:?} that were asked for"));
                }
                Ok(out)
            })());
        } else {
            run(p, (|| Ok(if sif::added_only(&read_old(p)?, &read_new(p)?) { vec![] } else { vec!["is not the CD's file plus added lines".to_string()] }))());
        }
    }
    for (p, _) in &e.add {
        run(p, (|| {
            let old = cab::expand(&read_old(DISPLAY_CAB)?)?.remove(0).1;
            Ok(if sif::added_only(&old, &read_new(p)?) { vec![] } else { vec!["is not the CD's display.inf plus added lines".to_string()] })
        })());
    }
    bad
}
