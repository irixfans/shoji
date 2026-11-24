//! The program loader against the 4.18 routines. `tests/arcs_loader_stock.txt` was recorded by
//! running SGI's routines under Unicorn (tests/record/arcs_loader.py) on scripted services; each scenario here sets up the same memory and answers, makes the same calls and
//! compares the return value, the order of every service call and print, and the watched memory.

use crate::arcs_loader as al;
use crate::config_tree_core::ext::{get_cstr, r32, reset as sim_reset, w32, w8, with, World};
use crate::loader_ext::{self as ext, set_hook};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

const FIXTURE: &str = include_str!("../tests/arcs_loader_stock.txt");

/// What a scenario scripts: answers per service and the file the models read.
#[derive(Default)]
struct Script {
    rets: HashMap<String, VecDeque<u32>>,
    last: HashMap<String, u32>,
    scalars: HashMap<String, u32>,
    file: Vec<u8>,
    pos: u32,
    paths: Vec<u32>,
}

type Shared = Rc<RefCell<Script>>;

fn num(s: &str) -> u32 {
    let (neg, s) = s.strip_prefix('-').map_or((false, s), |t| (true, t));
    let v = match s.strip_prefix("0x") {
        Some(h) => u32::from_str_radix(h, 16).unwrap(),
        None => s.parse::<u32>().unwrap(),
    };
    if neg { v.wrapping_neg() } else { v }
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The firmware's own buffers, in the order that fixes their model addresses.
fn buffers() -> Vec<(&'static str, u32, u32)> {
    vec![
        ("LOAD_TABLE", ext::static_buffer(&al::LOAD_TABLE), 0x470),
        ("PATH_TABLE", ext::static_buffer(&al::PATH_TABLE), 0x470),
        ("PATH_BUFFER", ext::static_buffer(&al::PATH_BUFFER), 0x100),
        ("NO_HEADER", ext::static_buffer(&al::NO_HEADER), 0x50),
    ]
}

fn resolve(tok: &str) -> u32 {
    let Some(name) = tok.strip_prefix('@') else { return num(tok) };
    let (name, off) = name.split_once('+').map_or((name, 0), |(n, o)| (n, num(o)));
    buffers().iter().find(|b| b.0 == name).unwrap_or_else(|| panic!("no buffer {name}")).1 + off
}

fn static_symbol(a: u32) -> Option<String> {
    buffers().into_iter().find(|(_, base, size)| (*base..base + size).contains(&a)).map(|(name, base, _)| format!("@{name}+{:x}", a - base))
}

fn word_symbol(a: u32) -> Option<String> {
    let frames = crate::arcs_loader_regs::SIM_FRAME_BASE;
    static_symbol(a).or_else(|| (frames..frames + 0x40000).contains(&a).then(|| "$stack".to_string()))
}

/// Hex of the bytes, a word that points at a static buffer as `<@NAME+off>`.
fn dump(data: &[u8]) -> String {
    data.chunks(4)
        .map(|c| match <[u8; 4]>::try_from(c).ok().and_then(|w| word_symbol(u32::from_be_bytes(w))) {
            Some(sym) => format!("<{sym}>"),
            None => hex(c),
        })
        .collect()
}

fn symbolize(a: u32) -> String {
    if let Some(sym) = static_symbol(a) {
        return sym;
    }
    if (crate::arcs_loader_regs::SIM_FRAME_BASE..crate::arcs_loader_regs::SIM_FRAME_BASE + 0x40000).contains(&a) {
        return "$stack".into();
    }
    format!("{a:#x}")
}

fn show(kind: char, v: u32) -> String {
    match kind {
        'i' => format!("{v:#x}"),
        's' => {
            if v == 0 {
                "null".into()
            } else {
                format!("\"{}\"", hex(&get_cstr(v)))
            }
        }
        'p' => symbolize(v),
        'q' => format!("{:#x}:{:#x}", r32(v), r32(v + 4)),
        _ => unreachable!(),
    }
}

fn kinds(name: &str) -> &'static str {
    match name {
        "Open" => "sip",
        "Read" => "ipip",
        "Seek" => "iqi",
        "Close" => "i",
        "strtab_init" => "p",
        "set_restart_flags" | "error_text" => "i",
        "split_descriptor_type" => "iii",
        "free_descriptor_range" | "fits_free_memory" | "range_unusable" => "ii",
        "strtab_get_entry" | "strtab_delete" => "sp",
        "strtab_add" => "ssp",
        "strtab_delete_by_name" => "sip",
        "path_variable_list" => "s",
        "split_path_list" => "pp",
        "run_program" => "ippii",
        "reloc_load" => "iiipp",
        "prompt_retry" => "iss",
        "load_elf32" | "load_elf64" => "sipp",
        _ => "",
    }
}

fn log(line: String) {
    with(|w: &mut World| w.log.push(line));
}

fn next_ret(s: &Shared, name: &str) -> u32 {
    let mut s = s.borrow_mut();
    if let Some(q) = s.rets.get_mut(name) {
        if q.len() > 1 {
            let v = q.pop_front().unwrap();
            s.last.insert(name.to_string(), v);
            return v;
        }
        if let Some(v) = q.front() {
            return *v;
        }
    }
    0
}

/// The services' model: the same answers the recorder gives.
fn service(s: &Shared, name: &str, a: &[u32]) -> u32 {
    if name == "env_table" {
        return s.borrow().scalars.get("ENV_TABLE").copied().unwrap_or(0);
    }
    let k = kinds(name);
    let shown: Vec<String> = k.chars().zip(a).map(|(c, v)| show(c, *v)).collect();
    log(format!("{name} {}", shown.join(" ")).trim_end().to_string());
    let rc = next_ret(s, name);
    match name {
        "Open" => {
            if rc == 0 {
                w32(a[2], s.borrow().scalars.get("FD").copied().unwrap_or(3));
            }
        }
        "Read" => {
            if rc == 0 {
                let mut sc = s.borrow_mut();
                let k = (a[2] as usize).min(sc.file.len().saturating_sub(sc.pos as usize));
                for i in 0..k {
                    w8(a[1] + i as u32, u32::from(sc.file[sc.pos as usize + i]));
                }
                sc.pos += k as u32;
                w32(a[3], k as u32);
            } else {
                w32(a[3], 0);
            }
        }
        "Seek" => {
            if rc == 0 {
                s.borrow_mut().pos = r32(a[1] + 4);
            }
        }
        "split_path_list" => {
            for (i, p) in s.borrow().paths.iter().enumerate() {
                w32(a[1] + 4 * i as u32, *p);
            }
        }
        "strtab_init" => w32(a[0] + 0x46c, 0),
        "strtab_delete" | "strtab_add" => {
            if rc == 0 {
                let last = a[a.len() - 1];
                w32(last + 0x46c, r32(last + 0x46c) + 1);
            }
        }
        _ => {}
    }
    rc
}

fn get_scalar(s: &Shared, name: &str) -> u32 {
    match name {
        "OPPOSITE_ENDIAN" => *al::OPPOSITE_ENDIAN.get(),
        "FIXED_ADDRESS" => *al::FIXED_ADDRESS.get(),
        "LOAD_STARTED" => *al::LOAD_STARTED.get(),
        "LOAD_LIST" => *al::LOAD_LIST.get(),
        "LOAD_NEWEST" => *al::LOAD_NEWEST.get(),
        "DEBUG_NODE" => *al::DEBUG_NODE.get(),
        "DEBUG_FILE" => *al::DEBUG_FILE.get(),
        "DEBUG" => ext::debug_level(),
        "VERBOSE" => ext::verbose_level(),
        other => s.borrow().scalars.get(other).copied().unwrap_or_else(|| panic!("no variable {other}")),
    }
}

fn set_scalar(s: &Shared, name: &str, v: u32) {
    match name {
        "OPPOSITE_ENDIAN" => *al::OPPOSITE_ENDIAN.get() = v,
        "FIXED_ADDRESS" => *al::FIXED_ADDRESS.get() = v,
        "LOAD_STARTED" => *al::LOAD_STARTED.get() = v,
        "LOAD_LIST" => *al::LOAD_LIST.get() = v,
        "LOAD_NEWEST" => *al::LOAD_NEWEST.get() = v,
        "DEBUG_NODE" => *al::DEBUG_NODE.get() = v,
        "DEBUG_FILE" => *al::DEBUG_FILE.get() = v,
        "DEBUG" => ext::set_levels(Some(v), None),
        "VERBOSE" => ext::set_levels(None, Some(v)),
        other => {
            s.borrow_mut().scalars.insert(other.to_string(), v);
        }
    }
}

/// The routines by the recorder's names; None for a name that is not one.
fn call(name: &str, a: &[u32]) -> Option<Option<u32>> {
    let a5 = |i: usize| a.get(i).copied().unwrap_or(0);
    let value = |v: u32| Some(Some(v));
    let none = || Some(None);
    match name {
        "loader_list_init" => {
            al::loader_list_init();
            none()
        }
        "load" => value(al::arcs_loader_fn_014858(a[0], a[1], a[2], a[3])),
        "load_top" => value(al::arcs_loader_fn_014928(a[0], a[1])),
        "invoke" => value(al::arcs_loader_fn_01499c(a[0], a[1], a[2], a[3], a5(4))),
        "invoke_private" => value(al::arcs_loader_fn_014c48(a[0], a[1], a[2], a[3], a5(4))),
        "execute" => value(al::warning(a[0], a[1], a[2], a[3])),
        "execute_top" => value(al::arcs_loader_fn_014db8(a[0], a[1], a[2], a[3])),
        "note_pages" => value(al::arcs_loader_fn_014de0(a[0], a[1])),
        "loadbin" => value(al::loadbin(a[0], a[1], a[2])),
        "load_omagic" => value(al::arcs_loader_fn_0154c4(a[0], a[1], a[2], a[3])),
        "load_reloc_file" => value(al::arcs_loader_fn_015818(a[0], a[1], a[2], a[3], a5(4))),
        "loadit" => value(al::loadit(a[0], a[1], a[2], a[3])),
        "start_program" => value(al::arcs_loader_fn_015b08(a[0], a[1], a[2], a[3])),
        "add_node" => value(al::arcs_loader_fn_015b64(a[0], a[1])),
        "free_node" => value(al::arcs_loader_fn_015cc4(a[0])),
        "cannot_load" => {
            al::arcs_loader_fn_015e2c(a[0], a[1], a[2], a[3], a5(4));
            none()
        }
        _ => None,
    }
}

/// Run one scenario's lines; its expected results are the `RET`, `LOG`, `VARS` and `MEM` lines after each call.
fn run(name: &str, lines: &[&str]) {
    sim_reset();
    ext::reset_loader();
    for v in [&al::OPPOSITE_ENDIAN, &al::FIXED_ADDRESS, &al::LOAD_STARTED, &al::LOAD_LIST, &al::LOAD_NEWEST, &al::DEBUG_NODE, &al::DEBUG_FILE] {
        *v.get() = 0;
    }
    let script: Shared = Rc::new(RefCell::new(Script::default()));
    {
        let s = script.clone();
        set_hook(Box::new(move |n, a| service(&s, n, a)));
    }
    let mut watch_vars: Vec<String> = Vec::new();
    let mut watch_mem: Vec<(String, u32, u32)> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let f: Vec<&str> = lines[i].split_whitespace().collect();
        i += 1;
        let Some(op) = f.first() else { continue };
        match *op {
            "#" | "SCEN" => {}
            c if c.starts_with('#') => {}
            "VAR" => set_scalar(&script, f[1], resolve(f[2])),
            "W32" => w32(resolve(f[1]), resolve(f[2])),
            "WB" => {
                for (k, b) in unhex(f[2]).iter().enumerate() {
                    w8(resolve(f[1]) + k as u32, u32::from(*b));
                }
            }
            "SVC" => {
                script.borrow_mut().rets.insert(f[1].to_string(), f[2].split(',').map(resolve).collect());
            }
            "FILE" => {
                let mut s = script.borrow_mut();
                s.file = unhex(f[1]);
                s.pos = 0;
            }
            "PATHS" => script.borrow_mut().paths = f[1..].iter().map(|x| resolve(x)).collect(),
            "ENV" => {
                let n = get_cstr_of(f[1]);
                with(|w: &mut World| w.env.insert(n, resolve(f[2])));
            }
            "MALLOCFAIL" => with(|w: &mut World| w.fail_after = Some(f[1].parse().unwrap())),
            "WATCHMEM" => watch_mem.push((f[1].to_string(), resolve(f[1]), num(f[2]))),
            "WATCHVAR" => watch_vars.extend(f[1..].iter().map(|x| x.to_string())),
            "CALL" => {
                let args: Vec<u32> = f[2..].iter().map(|x| resolve(x)).collect();
                with(|w: &mut World| w.log.clear());
                let ret = call(f[1], &args).unwrap_or_else(|| panic!("{name}: no routine {}", f[1]));
                // The expected lines follow in the fixture.
                let mut want_ret = None;
                let mut want_log = Vec::new();
                let mut want_vars = None;
                let mut want_mem = Vec::new();
                while i < lines.len() {
                    let l = lines[i];
                    if let Some(v) = l.strip_prefix("RET ") {
                        want_ret = Some(v.to_string());
                    } else if let Some(v) = l.strip_prefix("LOG ") {
                        want_log.push(v.to_string());
                    } else if let Some(v) = l.strip_prefix("VARS ") {
                        want_vars = Some(v.to_string());
                    } else if l.starts_with("MEM ") {
                        want_mem.push(l.to_string());
                    } else {
                        break;
                    }
                    i += 1;
                }
                let got_log = with(|w: &mut World| std::mem::take(&mut w.log));
                let got_ret = ret.map_or("-".to_string(), |v| format!("{v:#x}"));
                assert_eq!(Some(got_ret), want_ret, "{name}: return of {}", lines[i - 1 - want_log.len()]);
                assert_eq!(got_log, want_log, "{name}: log of {}", f.join(" "));
                if let Some(want) = want_vars {
                    let got: Vec<String> = watch_vars.iter().map(|n| format!("{n}={:#x}", get_scalar(&script, n))).collect();
                    assert_eq!(got.join(" "), want, "{name}: variables after {}", f.join(" "));
                }
                for ((token, a, n), want) in watch_mem.iter().zip(&want_mem) {
                    let got: Vec<u8> = (0..*n).map(|k| crate::config_tree_core::ext::r8(a + k) as u8).collect();
                    assert_eq!(format!("MEM {token} {}", dump(&got)), *want, "{name}: memory after {}", f.join(" "));
                }
            }
            other => panic!("{name}: unknown line {other}"),
        }
    }
}

fn get_cstr_of(s: &str) -> Vec<u8> {
    s.as_bytes().to_vec()
}

#[test]
fn the_program_loader_matches_the_stock_routines() {
    let mut name = String::new();
    let mut lines: Vec<&str> = Vec::new();
    let mut count = 0;
    for l in FIXTURE.lines().chain(std::iter::once("SCEN end")) {
        if let Some(n) = l.strip_prefix("SCEN ") {
            if !name.is_empty() {
                run(&name, &lines);
                count += 1;
            }
            name = n.to_string();
            lines.clear();
        } else if !l.trim().is_empty() {
            lines.push(l);
        }
    }
    assert!(count > 0);
}
