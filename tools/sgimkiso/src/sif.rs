//! TXTSETUP.SIF editing, a port of tools/ntsetup/sifedit.py: lines are only ever inserted, never changed or removed.
//! Text is the file's bytes read as Latin-1 (`latin1`/`unlatin1`), so every byte survives.
use std::collections::BTreeSet;
use toml::Table;

pub type Add = Vec<(String, Vec<String>)>;

pub fn latin1(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}

pub fn unlatin1(s: &str) -> Vec<u8> {
    s.chars().map(|c| c as u32 as u8).collect()
}

/// The inside of a `[section]` line, or None.
pub fn section(line: &str) -> Option<&str> {
    let t = line.trim_start();
    let t = t.strip_prefix('[')?.trim_end();
    t.strip_suffix(']')
}

fn is_entry(l: &str) -> bool {
    let t = l.trim();
    !(t.is_empty() || t == "\x1a" || l.trim_start().starts_with(';') || l.trim_start().starts_with('['))
}

pub fn entries<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    lines.iter().copied().filter(|l| is_entry(l)).collect()
}

/// [(name or None, lines)]: the file as header and body, in order; line endings dropped.
pub fn split_sections(text: &str) -> Vec<(Option<String>, Vec<String>)> {
    let mut out: Vec<(Option<String>, Vec<String>)> = vec![(None, vec![])];
    for line in text.split('\n') {
        let line = line.trim_end_matches('\r');
        match section(line) {
            Some(n) => out.push((Some(n.to_string()), vec![])),
            None => out.last_mut().unwrap().1.push(line.to_string()),
        }
    }
    out
}

/// WINNT.SIF without the sections that make text mode unattended. A blank disk cannot run text mode unattended (it needs the local source `winnt` stages),
/// so the HAL, display and storage drivers come from TXTSETUP.SIF and the rest of the answers stay for GUI mode.
pub fn interactive_answers(winnt: &[u8]) -> Vec<u8> {
    let text = latin1(winnt);
    let mut keep = true;
    let mut out = vec![];
    for line in text.split_inclusive('\n') {
        if let Some(n) = section(line.trim_end()) {
            keep = !["data", "unattended", "massstoragedrivers", "displaydrivers"].contains(&n.to_lowercase().as_str());
        }
        if keep {
            out.push(line);
        }
    }
    unlatin1(&out.concat())
}

/// TEXT with ADD's lines inserted after the last entry of each section, in the file's own line ending. Errors unless the result is the original plus added lines.
pub fn extend(text: &str, add: &Add) -> Result<String, String> {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<&str> = text.split(eol).collect();
    let mark = match lines.last() {
        Some(&m) if m.is_empty() || m == "\x1a" => lines.pop(),
        _ => None,
    };
    let mut heads: Vec<(String, usize)> = vec![];
    for (i, l) in lines.iter().enumerate() {
        if let Some(n) = section(l) {
            heads.push((n.to_lowercase(), i));
        }
    }
    let mut inserts: Vec<(usize, Vec<String>)> = vec![];
    let mut tail: Vec<String> = vec![];
    for (sec, new) in add {
        let where_: Vec<usize> = heads.iter().filter(|(n, _)| *n == sec.to_lowercase()).map(|(_, i)| *i).collect();
        if where_.len() > 1 {
            return Err(format!("[{sec}] appears {} times in the file", where_.len()));
        }
        let Some(&at) = where_.first() else {
            tail.push(String::new());
            tail.push(format!("[{sec}]"));
            tail.extend(new.iter().cloned());
            continue;
        };
        let nxt = heads.iter().map(|(_, i)| *i).filter(|&j| j > at).min().unwrap_or(lines.len());
        let last = (at + 1..nxt).filter(|&j| is_entry(lines[j])).last().unwrap_or(at);
        match inserts.iter_mut().find(|(i, _)| *i == last + 1) {
            Some((_, v)) => v.extend(new.iter().cloned()),
            None => inserts.push((last + 1, new.clone())),
        }
    }
    let mut out: Vec<String> = vec![];
    for (i, l) in lines.iter().enumerate() {
        if let Some((_, v)) = inserts.iter().find(|(j, _)| *j == i) {
            out.extend(v.iter().cloned());
        }
        out.push(l.to_string());
    }
    if let Some((_, v)) = inserts.iter().find(|(j, _)| *j == lines.len()) {
        out.extend(v.iter().cloned());
    }
    out.extend(tail);
    let mut s = out.join(eol);
    if let Some(m) = mark {
        s.push_str(eol);
        s.push_str(m);
    }
    if !added_only(text.as_bytes(), s.as_bytes()) {
        return Err("the extended file is not the original plus added lines".into());
    }
    Ok(s)
}

/// True when OLD's lines are a subsequence of NEW's, in order; lines end at LF, so a CR stays in its line.
pub fn added_only(old: &[u8], new: &[u8]) -> bool {
    let a: Vec<&[u8]> = old.split(|&c| c == b'\n').collect();
    let mut i = 0;
    for line in new.split(|&c| c == b'\n') {
        if i < a.len() && line == a[i] {
            i += 1;
        }
    }
    i == a.len()
}

pub fn section_body(text: &str, name: &str) -> Option<Vec<String>> {
    for (sec, body) in split_sections(text) {
        if sec.is_some_and(|s| s.eq_ignore_ascii_case(name)) {
            let refs: Vec<&str> = body.iter().map(|s| s.as_str()).collect();
            return Some(entries(&refs).into_iter().map(String::from).collect());
        }
    }
    None
}

fn unq(s: &str) -> &str {
    s.trim().trim_matches('"')
}

/// [(key, value)] of the `key = value` entries of a section: quotes off both, the key lower case.
pub fn pairs(text: &str, name: &str) -> Vec<(String, String)> {
    section_body(text, name)
        .unwrap_or_default()
        .iter()
        .filter_map(|l| l.split_once('=').map(|(k, v)| (unq(k).to_lowercase(), unq(v).to_string())))
        .collect()
}

pub fn quote(value: &str, force: bool) -> String {
    let plain = !value.is_empty() && value.chars().all(|c| c.is_ascii_alphanumeric() || "_*-".contains(c));
    if force || !plain { format!("\"{value}\"") } else { value.to_string() }
}

/// The retail [SEC] line whose last field is SERVICE, or the one called KEY. Errors unless exactly one matches.
pub fn stock_entry(sif: &str, sec: &str, service: &str, key: Option<&str>) -> Result<(String, String), String> {
    let mut found = vec![];
    for l in section_body(sif, sec).unwrap_or_default() {
        if let Some((k, v)) = l.split_once('=') {
            let hit = match key {
                Some(key) => k.trim().eq_ignore_ascii_case(key),
                None => unq(v.rsplit(',').next().unwrap_or("")).eq_ignore_ascii_case(service),
            };
            if hit {
                found.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
    }
    if found.len() != 1 {
        return Err(format!("[{sec}] has {} retail entries for service {service}{}; name the one with stock_key", found.len(), key.map(|k| format!(" and key {k}")).unwrap_or_default()));
    }
    Ok(found.remove(0))
}

fn s<'a>(d: &'a Table, k: &str) -> Option<&'a str> {
    d.get(k).and_then(|v| v.as_str())
}

fn req<'a>(d: &'a Table, k: &str) -> Result<&'a str, String> {
    s(d, k).ok_or_else(|| format!("driver {}: {k} is missing", s(d, "name").unwrap_or("?")))
}

/// The file name of a driver's display DLL: what its `dll` build name gives.
pub fn dll_file(d: &Table) -> Option<String> {
    s(d, "dll").filter(|x| !x.is_empty()).map(|x| x.split_once(':').map(|p| p.1).unwrap_or("").to_lowercase())
}

pub fn routes(d: &Table) -> Vec<&str> {
    d.get("routes").and_then(|r| r.as_array()).map(|a| a.iter().filter_map(|v| v.as_str()).collect()).unwrap_or_default()
}

/// Adds a line to a section, once: two computers of a family that share one HAL file name it once.
fn put(add: &mut Add, sec: &str, line: String) {
    match add.iter_mut().find(|(s, _)| s == sec) {
        Some((_, v)) if v.contains(&line) => {}
        Some((_, v)) => v.push(line),
        None => add.push((sec.to_string(), vec![line])),
    }
}

/// What the text-mode [[driver]] tables add: the maps for their identifiers, the entries, the file lists and the loader's list. A `stock` driver adds
/// only the maps and copies of the retail entries for that stock service.
pub fn driver_lines(drivers: &[Table], sif: &str) -> Result<Add, String> {
    let mut add: Add = vec![];
    for d in drivers {
        if !routes(d).contains(&"text") {
            continue;
        }
        let n = req(d, "name")?;
        let cls = req(d, "class")?;
        if cls == "computer" {
            let file = req(d, "file")?;
            put(&mut add, "Computer", format!("{n} = \"{}\",files.none", req(d, "description")?));
            put(&mut add, "Map.Computer", format!("{n} = {}", quote(req(d, "identifier")?, false)));
            put(&mut add, "Hal", format!("{n} = {file}, ,hal.dll"));
            put(&mut add, "Hal.Load", format!("{n} = {file}"));
            put(&mut add, "SourceDisksFiles.mips", format!("{file} = 1,,,,,,_x,1,3"));
            continue;
        }
        if cls == "scsi" {
            put(&mut add, "Map.SCSI", format!("{n} = *{}", req(d, "identifier")?));
            if s(d, "sys").is_some() {
                put(&mut add, "SCSI.Load", format!("{n} = {n}.sys,4"));
                put(&mut add, "SCSI", format!("{n} = \"{}\"", req(d, "description")?));
                put(&mut add, "SourceDisksFiles.mips", format!("{n}.sys = 1,,,,,,_x,4,1"));
            }
            continue;
        }
        if let Some(stock) = s(d, "stock") {
            put(&mut add, "Map.Keyboard", format!("{n} = {}", quote(req(d, "identifier")?, false)));
            put(&mut add, "Map.Mouse", format!("{} = {}", req(d, "pointer_key")?, quote(req(d, "pointer_identifier")?, true)));
            put(&mut add, "Keyboard", format!("{n} = {}", stock_entry(sif, "Keyboard", stock, s(d, "stock_key"))?.1));
            put(&mut add, "Mouse", format!("{} = {}", req(d, "pointer_key")?, stock_entry(sif, "Mouse", stock, s(d, "stock_pointer_key"))?.1));
            continue;
        }
        let files = format!("files.{n}");
        put(&mut add, "SourceDisksFiles.mips", format!("{n}.sys = 1,,,,,,_x,4,1"));
        let dll = dll_file(d);
        if let Some(dll) = &dll {
            put(&mut add, "SourceDisksFiles.mips", format!("{dll} = 1,,,,,,,2,1"));
        }
        if cls == "keyboard" {
            put(&mut add, "Map.Keyboard", format!("{n} = {}", quote(req(d, "identifier")?, false)));
            put(&mut add, "Map.Mouse", format!("{} = {}", req(d, "pointer_key")?, quote(req(d, "pointer_identifier")?, true)));
            put(&mut add, "Keyboard", format!("{n} = \"{}\",{files},{n}", req(d, "description")?));
            put(&mut add, "Mouse", format!("{} = \"{}\",{files},{n}", req(d, "pointer_key")?, req(d, "pointer_description")?));
            put(&mut add, "Extenders.Load", format!("{n} = {n}.sys,4"));
        } else if cls == "display" {
            let id = req(d, "identifier")?;
            let pat = if s(d, "match").unwrap_or("substring") == "substring" { format!("*{id}") } else { quote(id, true) };
            put(&mut add, "Map.Display", format!("{n} = {pat}"));
            put(&mut add, "Display.Load", format!("{n} = {n}.sys"));
            put(&mut add, "Display", format!("{n} = \"{}\",{files}", req(d, "description")?));
        }
        put(&mut add, &files, format!("{n}.sys,4"));
        if let Some(dll) = &dll {
            put(&mut add, &files, format!("{dll},2"));
        }
    }
    Ok(add)
}

fn clash(ours: &str, retail: &str) -> bool {
    let (o, r) = (ours.trim_start_matches('*').to_lowercase(), retail.trim_start_matches('*').to_lowercase());
    match (ours.starts_with('*'), retail.starts_with('*')) {
        (true, true) => o.contains(&r) || r.contains(&o),
        (true, false) => r.contains(&o),
        (false, true) => o.contains(&r),
        (false, false) => o == r,
    }
}

fn key_of(l: &str) -> String {
    l.split_once('=').map(|p| p.0).unwrap_or(l).trim().to_string()
}

/// Problems between the text-mode drivers and the retail SIF: a map pattern one of its patterns matches (or ours match), a key or a file name it
/// already has, and two drivers with one pattern.
pub fn retail_collisions(sif: &str, drivers: &[Table]) -> Vec<String> {
    let add = match driver_lines(drivers, sif) {
        Ok(a) => a,
        Err(e) => return vec![e],
    };
    let mut bad = vec![];
    let mut mine: Vec<(String, String, String)> = vec![];
    for (sec, lines) in &add {
        if sec.to_lowercase().starts_with("map.") {
            for l in lines {
                let (k, v) = l.split_once('=').unwrap_or((l, ""));
                mine.push((sec.to_lowercase(), k.trim().to_lowercase(), unq(v).to_string()));
            }
        }
    }
    for (i, (sec, key, pat)) in mine.iter().enumerate() {
        for (k, v) in pairs(sif, sec) {
            if clash(pat, &v) {
                bad.push(format!("[{sec}] {key} = {pat:?} matches the retail pattern {k} = {v:?}"));
            }
            if &k == key {
                bad.push(format!("[{sec}] key {key} is a retail key"));
            }
        }
        for (sec2, key2, pat2) in &mine[..i] {
            if sec2 == sec && clash(pat, pat2) {
                bad.push(format!("[{sec}] {key} = {pat:?} matches {key2} = {pat2:?}, a pattern of another driver"));
            }
        }
    }
    for (sec, lines) in &add {
        let low = sec.to_lowercase();
        if low.starts_with("map.") || low.starts_with("sourcedisksfiles") || low.starts_with("files.") {
            continue;
        }
        let have: BTreeSet<String> = pairs(sif, sec).into_iter().map(|p| p.0).collect();
        for l in lines {
            if have.contains(&key_of(l).to_lowercase()) {
                bad.push(format!("[{sec}] key {} is already in the retail file", key_of(l)));
            }
        }
    }
    let taken: BTreeSet<String> = ["SourceDisksFiles", "SourceDisksFiles.mips"].iter().flat_map(|s| pairs(sif, s)).map(|p| p.0).collect();
    for (sec, lines) in &add {
        if sec == "SourceDisksFiles.mips" {
            for l in lines {
                if taken.contains(&key_of(l).to_lowercase()) {
                    bad.push(format!("{} is a retail source file", key_of(l)));
                }
            }
        }
    }
    bad
}

/// The retail TXTSETUP.SIF (bytes) with the drivers' lines inserted, in the file's own line endings.
pub fn extended(sif: &[u8], drivers: &[Table]) -> Result<Vec<u8>, String> {
    let text = latin1(sif);
    let bad = retail_collisions(&text, drivers);
    if !bad.is_empty() {
        return Err(bad.join("; "));
    }
    Ok(unlatin1(&extend(&text, &driver_lines(drivers, &text)?)?))
}
