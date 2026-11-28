//! Host tests: each scenario recorded from the stock routines (`tests/record/fs_dvh.py`) replays on the
//! Rust and compares the result, the calls made and the memory watched.

use super::sim::{install_driver, pattern_disk, script};
use super::*;
use crate::config_tree_core::ext::{reset, take_log, with};
use crate::config_tree_core_regs::{SIM_HEAP_BASE, SIM_STACK};

const STOCK: &str = include_str!("../../tests/fs_dvh_stock.txt");

fn num(s: &str) -> u32 {
    match s.strip_prefix("0x") {
        Some(h) => u32::from_str_radix(h, 16).unwrap(),
        None => s.parse::<i64>().unwrap() as u32,
    }
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn configure(words: &[&str]) {
    let v = |i: usize| num(words[i]);
    match words[0] {
        "debug" => script(|s| s.debug = v(1)),
        "header" => script(|s| s.header = unhex(words[1])),
        "disk" => script(|s| s.disk = pattern_disk(v(1))),
        "fail" => script(|s| s.fail.push((words[1].to_string(), v(2), v(3), v(4)))),
        "short" => script(|s| s.short.push((v(1), v(2)))),
        "malloc_after" => with(|w| w.fail_after = Some(w.allocs + v(1))),
        other => panic!("no CFG {other}"),
    }
}

/// The registration the init routine made, in the words the recording logs: whether the routine is
/// the one the init registered, the type mask and the name.
fn registration() -> Vec<String> {
    let node = SIM_HEAP_BASE;
    let routine = crate::arcs_path_resolve::path_match_name(static_addr(NAME_DVH), 3);
    let entry = r32(node) == SIM_DRIVER + 4 && routine == r32(node);
    let name = if routine == 0 { String::new() } else { hex(b"dvh") };
    vec![format!("register entry={} mask={} name={name}", u32::from(entry), r32(node + 4))]
}

fn call(name: &str, arg: u32) -> u32 {
    match name {
        "init" => {
            // The device-name list is a static the path tests record against too.
            let _guard = crate::config_tree_core::tests::SERIAL.lock().unwrap_or_else(|e| e.into_inner());
            dvh_init();
            let log = registration();
            *crate::arcs_path_resolve::DEVICE_NAMES.get() = 0;
            take_log();
            for line in log {
                with(|w| w.log.push(line));
            }
            0
        }
        "entry" => dvh_entry(arg),
        "probe" => dvh_probe(arg),
        "open" => dvh_open(arg),
        "dir" => dvh_directory_entry(arg),
        "read" => dvhread(arg),
        "write" => dvhwrite(arg),
        "status" => dvh_read_status(arg),
        "close" => dvh_close(arg),
        "info" => dvh_file_information(arg),
        "checksum" => volume_header_checksum(arg),
        "swap" => {
            volume_header_swap_fields(arg);
            0
        }
        "valid" => volume_header_valid(arg),
        other => panic!("no routine {other}"),
    }
}

/// What a watch line shows: bytes, or words with stack addresses (which differ between a run on the
/// firmware and on the model) as `S`.
fn dump(kind: &str, addr: u32, n: u32) -> String {
    if kind == "MEM" {
        hex(&(0..n).map(|i| r8(addr + i) as u8).collect::<Vec<_>>())
    } else {
        let word = |i: u32| match r32(addr + 4 * i) {
            w if (SIM_STACK..SIM_STACK + 0x1000).contains(&w) => "S".to_string(),
            w => format!("{w:x}"),
        };
        (0..n).map(word).collect::<Vec<_>>().join(" ")
    }
}

struct Expect {
    ret: u32,
    log: Vec<String>,
    watch: Vec<(String, u32, String)>,
}

fn check(name: &str, call_no: usize, ret: u32, want: &Expect) {
    let ctx = format!("{name} call {call_no}");
    assert_eq!(ret, want.ret, "return of {ctx}");
    assert_eq!(take_log(), want.log, "calls of {ctx}");
    for (kind, addr, text) in &want.watch {
        let n = if kind == "MEM" { text.len() as u32 / 2 } else { text.split(' ').count() as u32 };
        assert_eq!(dump(kind, *addr, n), *text, "{kind} at {addr:#x} after {ctx}");
    }
}

#[test]
fn stock_scenarios() {
    let (mut name, mut scenarios, mut calls) = (String::new(), 0, 0);
    let mut pending: Option<(usize, u32, Expect)> = None;
    for line in STOCK.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
        let words: Vec<&str> = rest.split(' ').filter(|w| !w.is_empty()).collect();
        match cmd {
            "RET" | "LOG" | "MEM" | "MEMW" => {
                let (_, _, want) = pending.as_mut().expect("expectation before a call");
                match cmd {
                    "RET" => want.ret = num(words[0]),
                    "LOG" => want.log.push(rest.to_string()),
                    _ => want.watch.push((cmd.to_string(), num(words[0]), words[1..].join(" "))),
                }
                continue;
            }
            _ => {}
        }
        if let Some((n, ret, want)) = pending.take() {
            check(&name, n, ret, &want);
        }
        match cmd {
            "SCENARIO" => {
                name = words[0].to_string();
                reset();
                script(|s| *s = Default::default());
                install_driver();
                calls = 0;
                scenarios += 1;
            }
            "CFG" => configure(&words),
            "W" => w32(num(words[0]), num(words[1])),
            "B" => unhex(words[1]).iter().enumerate().for_each(|(i, b)| w8(num(words[0]) + i as u32, u32::from(*b))),
            "CALL" => {
                calls += 1;
                let ret = call(words[0], num(words[1]));
                pending = Some((calls, ret, Expect { ret: 0, log: Vec::new(), watch: Vec::new() }));
            }
            other => panic!("no command {other}"),
        }
    }
    if let Some((n, ret, want)) = pending.take() {
        check(&name, n, ret, &want);
    }
    assert!(scenarios > 100, "{scenarios} scenarios");
}
