//! Host tests of the ARCS modules. The fixtures in `tests/arcs_*_stock.txt` were recorded from
//! the 4.18 firmware's own routines run under an emulator with the same stand-in library; each
//! replays its setup lines and its calls here and compares return value, log, memory and statics.

use super::sim;
use crate::config_tree_core_regs::{CRC32_POLYNOMIAL, SIM_STACK, SIM_WATCHED};
use super::*;
use crate::config_ip32 as ip32;
use std::sync::Mutex;

/// Held by tests that change the device-name list or the other statics the path tests record.
pub(crate) static SERIAL: Mutex<()> = Mutex::new(());

fn reset_all() {
    sim::reset();
    RESETS.iter().for_each(|f| f());
    TEST_INSTALLERS.with(|t| *t.borrow_mut() = [0; 3]);
}

thread_local!(static TEST_INSTALLERS: std::cell::RefCell<[u32; 3]> = const { std::cell::RefCell::new([0; 3]) });

extern "C" fn installer_0(parent: u32) {
    call1(TEST_INSTALLERS.with(|t| t.borrow()[0]), parent);
}
extern "C" fn installer_1(parent: u32) {
    call1(TEST_INSTALLERS.with(|t| t.borrow()[1]), parent);
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for b in data {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { crc >> 1 ^ CRC32_POLYNOMIAL } else { crc >> 1 };
        }
    }
    !crc
}

fn num(s: &str) -> u32 {
    match s.strip_prefix("0x") {
        Some(h) => u32::from_str_radix(h, 16).unwrap(),
        None => s.parse::<i64>().unwrap() as u32,
    }
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

/// What a scripted stand-in function does; see the recorder.
fn scripted(kind: &str, addr: u32, params: &[&str]) -> impl FnMut(&[u32]) -> u32 + 'static {
    let param = |name: &str| params.iter().find_map(|p| p.strip_prefix(name)?.strip_prefix('=').map(str::to_string));
    let kind = kind.to_string();
    let n = param("n").map_or(0, |v| num(&v));
    let ret = param("ret").map_or(0, |v| num(&v));
    let err = param("err").map_or(0, |v| num(&v));
    let cap = param("count").map(|v| num(&v));
    let fill = param("fill").is_some();
    let set_mode = param("setmode").map_or(0, |v| num(&v));
    let register = param("reg").map(|v| num(&v));
    let rcs: Vec<(u32, u32)> = param("rc")
        .map(|v| v.split(',').map(|kv| { let (k, x) = kv.split_once(':').unwrap(); (num(k), num(x)) }).collect())
        .unwrap_or_default();
    move |a: &[u32]| {
        if kind == "log" {
            let args: Vec<String> = a.iter().take(n as usize).map(|v| format!("{v:#x}")).collect();
            sim::with(|w| w.log.push(format!("fn {addr:#x} {}", args.join(" "))));
            if let Some(routine) = register {
                register_install_node(a[0], routine);
            }
            return ret;
        }
        let (e, op) = if kind == "driver" { (a[1], r32(a[1])) } else { (a[0] - 0x38, r32(a[0])) };
        let label = if kind == "driver" { format!("drv {addr:#x} op={op} mode={:#x}", r32(e + 0x2c)) } else { format!("fs {addr:#x} op={op}") };
        sim::with(|w| w.log.push(label));
        let rc = rcs.iter().find(|(k, _)| *k == op).map_or(0, |(_, v)| *v);
        if matches!(op, 3 | 4 | 5) {
            if let Some(cap) = cap {
                w32(e + 0x10, r32(e + 0x10).min(cap));
            }
            if fill && op == 3 {
                for i in 0..r32(e + 0x10) {
                    w8(r32(e + 0x0c) + i, 0x30 + (i & 15) + (r32(e + 0x1c) & 3));
                }
            }
        }
        if kind == "driver" && op == 1 {
            w32(e + 0x2c, r32(e + 0x2c) | set_mode);
        }
        if rc != 0 {
            w32(e + 0x20, err);
        }
        rc
    }
}

type Calls = fn(&str, &[u32]) -> Option<u32>;
type Statics = fn(&str) -> Option<u32>;
type SetStatic = fn(&str, u32) -> bool;

/// Each module's test support: its calls, the statics it owns and what to reset.
const CALLS: &[Calls] = &[tree_call, super::tests_restart::call, super::tests_path::call, super::tests_io::call];
const STATICS: &[Statics] =
    &[tree_static, super::tests_restart::statics, super::tests_path::statics, super::tests_io::statics];
const SETTERS: &[SetStatic] = &[tree_set_static, super::tests_path::set_static, super::tests_io::set_static];
const RESETS: &[fn()] = &[
    reset_for_test,
    crate::arcs_restart_block::reset_for_test,
    crate::arcs_path_resolve::reset_for_test,
    crate::arcs_io::reset_for_test,
];

fn tree_static(name: &str) -> Option<u32> {
    if let Some(i) = name.strip_prefix("CLASS_SEARCH_RESULTS").and_then(|i| i.parse::<usize>().ok()) {
        return Some(CLASS_SEARCH_RESULTS.get()[i]);
    }
    Some(match name {
        "ROOT" => *ROOT.get(),
        "INSTALL_HEAD" => *INSTALL_HEAD.get(),
        "INSTALL_TAIL" => *INSTALL_TAIL.get(),
        "INSTALL_CURRENT" => *INSTALL_CURRENT.get(),
        "INSTALL_BATCH_TAIL" => *INSTALL_BATCH_TAIL.get(),
        "CLASS_SEARCH_COUNT" => *CLASS_SEARCH_COUNT.get(),
        _ => return None,
    })
}

fn tree_set_static(name: &str, v: u32) -> bool {
    match name {
        "ROOT" => *ROOT.get() = v,
        "CLASS_SEARCH_COUNT" => *CLASS_SEARCH_COUNT.get() = v,
        _ => return false,
    }
    true
}

fn static_value(name: &str) -> u32 {
    STATICS.iter().find_map(|f| f(name)).unwrap_or_else(|| panic!("no static {name}"))
}

fn set_static(name: &str, v: u32) {
    assert!(SETTERS.iter().any(|f| f(name, v)), "cannot set {name}");
}

/// Words of the model's memory the recorder watches.
fn watched(a: u32) -> bool {
    SIM_WATCHED
        .iter()
        .any(|(lo, hi)| (*lo..*hi).contains(&a))
}

fn call(name: &str, a: &[u32]) -> u32 {
    CALLS.iter().find_map(|f| f(name, a)).unwrap_or_else(|| panic!("no call {name}"))
}

fn tree_call(name: &str, a: &[u32]) -> Option<u32> {
    Some(match name {
        "GetChild" => GetChild(a[0]),
        "GetPeer" => GetPeer(a[0]),
        "GetParent" => GetParent(a[0]),
        "GetConfigurationData" => GetConfigurationData(a[0], a[1]),
        "AddChild" => AddChild(a[0], a[1], a[2]),
        "DeleteComponent" => DeleteComponent(a[0]),
        "SaveConfiguration" => SaveConfiguration(),
        "set_component_key" => set_component_key(a[0], a[1]),
        "register_install_node" => register_install_node(a[0], a[1]),
        "find_component_by_type" => find_component_by_type(a[0], a[1]),
        "find_component_by_key" => find_component_by_key(a[0], a[1]),
        "find_component_by_class" => {
            find_component_by_class(a[0]);
            0
        }
        "build_config_tree_a" => {
            build_config_tree_with(&[InstallRecord { routine: ip32::build_cpu_cache_memory, under: Under::Root, probe: None }]);
            0
        }
        "build_config_tree_b" => {
            build_config_tree_with(&[
                InstallRecord { routine: ip32::build_cpu_cache_memory, under: Under::Root, probe: None },
                InstallRecord { routine: installer_0, under: Under::Root, probe: None },
                InstallRecord { routine: installer_1, under: Under::Record(0), probe: None },
            ]);
            0
        }
        "build_root_component" => ip32::build_root_component(),
        "log2_ceil" => ip32::log2_ceil(a[0] as i32),
        "cpu_identifier_by_prid" => {
            ip32::cpu_identifier_by_prid(a[0]);
            0
        }
        "fpu_identifier_by_prid" => {
            ip32::fpu_identifier_by_prid(a[0]);
            0
        }
        "memory_component_key" => {
            ip32::memory_component_key(a[0]);
            0
        }
        "cache_component_key" => {
            ip32::cache_component_key(a[0]);
            0
        }
        _ => return None,
    })
}

/// Calls whose return value is the address of a firmware variable.
fn returns_static_address(name: &str) -> bool {
    matches!(name, "GetTime" | "GetSystemId")
}

/// A word of memory that should have changed: a number, or a pointer to a constant string.
#[derive(Debug, PartialEq)]
enum Word {
    Value(u32),
    String(Vec<u8>),
    /// An address on the stack, wherever the stack is.
    Stack,
}

struct Pending {
    name: String,
    args: Vec<u32>,
    ret: Option<u32>,
    log: Vec<String>,
    mem: Vec<(u32, Word)>,
    /// Count and checksum of a long list of changed words: transferred data.
    mem_hash: Option<(usize, u32)>,
    statics: Vec<(String, u32)>,
}

fn finish(p: Pending, shown: &mut std::collections::BTreeMap<String, u32>) {
    track_start();
    let ret = call(&p.name, &p.args);
    let mem: Vec<(u32, u32)> = track_changes().into_iter().filter(|(a, _)| watched(*a)).collect();
    let hashed = p.mem_hash.map(|_| {
        let text: String = mem.iter().map(|(a, v)| format!("{a:08x}:{v:08x},")).collect();
        (mem.len(), crc32(text.as_bytes()))
    });
    assert_eq!(hashed, p.mem_hash, "changed words after {} {:x?}", p.name, p.args);
    let mem = if hashed.is_some() { Vec::new() } else { mem };
    let mem: Vec<(u32, Word)> = mem
        .into_iter()
        .map(|(a, v)| match p.mem.iter().find(|(x, _)| *x == a) {
            Some((_, Word::String(_))) => (a, Word::String(get_cstr(v))),
            Some((_, Word::Stack)) => (a, if (SIM_STACK..SIM_STACK + 0x1000).contains(&v) { Word::Stack } else { Word::Value(v) }),
            _ => (a, Word::Value(v)),
        })
        .collect();
    let log = take_log();
    let context = format!("{} {:x?}", p.name, p.args);
    if let Some(want) = p.ret.filter(|_| !returns_static_address(&p.name)) {
        assert_eq!(ret, want, "return of {context}");
    }
    assert_eq!(log, p.log, "log of {context}");
    assert_eq!(mem, p.mem, "memory after {context}");
    shown.extend(p.statics.iter().cloned());
    for (name, want) in shown.iter() {
        assert_eq!(static_value(name), *want, "{name} after {context}");
    }
}

pub(super) fn run(text: &str) {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    reset_all();
    let mut pending: Option<Pending> = None;
    let mut shown = std::collections::BTreeMap::new();
    for line in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
        let words: Vec<&str> = rest.split(' ').filter(|w| !w.is_empty()).collect();
        match cmd {
            "RET" | "LOG" | "MEM" | "MEMH" | "MEMK" | "MEMS" | "ST" => {
                let p = pending.as_mut().expect("expectation before a call");
                match cmd {
                    "RET" => p.ret = Some(num(words[0])),
                    "LOG" => p.log.push(rest.to_string()),
                    "MEM" => p.mem.push((num(words[0]), Word::Value(num(words[1])))),
                    "MEMH" => p.mem_hash = Some((words[0].parse().unwrap(), u32::from_str_radix(words[1], 16).unwrap())),
                    "MEMK" => p.mem.push((num(words[0]), Word::Stack)),
                    "MEMS" => p.mem.push((num(words[0]), Word::String(unhex(words[1])))),
                    _ => p.statics.push((words[0].to_string(), num(words[1]))),
                }
                continue;
            }
            _ => {}
        }
        if let Some(p) = pending.take() {
            finish(p, &mut shown);
        }
        match cmd {
            "STR" => {
                put_cstr(Some(num(words[0])), &unhex(words.get(1).copied().unwrap_or("")));
            }
            "W32" => w32(num(words[0]), num(words[1])),
            "W16" => w16(num(words[0]), num(words[1])),
            "W8" => w8(num(words[0]), num(words[1])),
            "ENV" => with(|w| {
                w.env.insert(unhex(words[0]), num(words[1]));
            }),
            "SET" => {
                set_static(words[0], num(words[1]));
                shown.remove(words[0]);
            }
            "SIG" => with(|w| w.pending_signals = words.iter().map(|x| num(x)).collect()),
            "FAIL" => with(|w| w.fail_after = if words[0] == "-" { None } else { Some(w.allocs + num(words[0])) }),
            "CFG" => with(|w| {
                let v = num(words[1]);
                match words[0] {
                    "prid" => w.prid = v,
                    "memsize" => w.memory_bytes = v,
                    "isize" => w.geometry.icache_size = v,
                    "dsize" => w.geometry.dcache_size = v,
                    "ssize" => w.geometry.scache_size = v,
                    "ssize2" => w.geometry.scache_size_copy = v,
                    "tsize" => w.geometry.tcache_size = v,
                    "iline" => w.geometry.icache_line = v,
                    "dline" => w.geometry.dcache_line = v,
                    "sline" => w.geometry.scache_line = v,
                    "tline" => w.geometry.tcache_line = v,
                    other => panic!("no CFG {other}"),
                }
            }),
            "FN" => {
                let want = num(words[0]);
                let kind = words[1];
                let f = scripted(kind, want, &words[2..]);
                let got = register(f);
                assert_eq!(got, want, "function address");
                if kind == "log" {
                    if let Some(i) = words[2..].iter().find_map(|p| p.strip_prefix("slot=")) {
                        TEST_INSTALLERS.with(|t| t.borrow_mut()[i.parse::<usize>().unwrap()] = got);
                    }
                }
            }
            "CALL" => {
                pending = Some(Pending {
                    name: words[0].to_string(),
                    args: words[1..].iter().map(|x| num(x)).collect(),
                    ret: None,
                    log: Vec::new(),
                    mem: Vec::new(),
                    mem_hash: None,
                    statics: Vec::new(),
                });
            }
            other => panic!("no command {other}"),
        }
    }
    if let Some(p) = pending.take() {
        finish(p, &mut shown);
    }
}

#[test]
fn tree_operations_match_the_stock_routines() {
    run(include_str!("../../tests/arcs_tree_stock.txt"));
}



