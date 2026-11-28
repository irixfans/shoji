//! Replays `tests/scsi_stock.txt`: the 4.18 SCSI routines run under an emulator with the heap, the print
//! routines and the Adaptec driver replaced by scripted stand-ins, and the same stand-ins here. Each
//! `CALL` is followed by its `RET`, the `LOG` lines the stand-ins wrote, the words it changed (`MEM`)
//! and the statics. A `SCRIPT` line answers the next call of the stand-in; what a call leaves unused is dropped.

use crate::config_tree_core::ext::{reset, take_log, track_changes, track_start, with};
use crate::disk_dksc::*;
use crate::scsi_command_layer::*;
use crate::scsi_command_layer_regs::*;
use crate::scsi_ext::*;
use crate::scsi_glue::*;
use std::cell::RefCell;
use std::collections::VecDeque;

const STOCK: &str = include_str!("../tests/scsi_stock.txt");
const WATCHED: [(u32, u32); 4] =
    [(0x8140_0000, 0x8144_0000), (0x8106_ef00, 0x8106_f770), (0x8106_ea10, 0x8106_ee88), (0x81a4_0000, 0x81a4_1000)];
/// Stock's two routines that a caller hands to `027288`.
const STOCK_02985C: u32 = 0x8102_985c;
const STOCK_02987C: u32 = 0x8102_987c;

#[derive(Default)]
struct Script {
    scsi: VecDeque<(u32, u32, Vec<u8>)>,
    alloc: VecDeque<u32>,
    vh: VecDeque<u32>,
}

thread_local!(static SCRIPT: RefCell<Script> = RefCell::new(Script::default()));

fn log(line: String) {
    with(|w| w.log.push(line));
}

fn mock(name: &str, a: &[u32]) -> u32 {
    match name {
        "doscsi" => {
            let sub = a[0];
            let (len, cdb, request, routine) = (r32(sub + S_CDB_LENGTH), r32(sub + S_CDB), r32(sub + S_REQUEST), r32(sub + S_CALLBACK));
            let bytes: String = (0..len).map(|i| format!("{:02x}", r8(cdb + i))).collect();
            log(format!(
                "doscsi sub={sub:#x} cdb={bytes} timeout={} cb={} flags={:#x} count={:#x} buf={:#x}",
                r32(sub + S_TIMEOUT),
                u32::from(routine != 0),
                r32(request + R_FLAGS),
                r32(request + R_COUNT),
                r32(request + R_BUFFER)
            ));
            let (host, status, data) = SCRIPT.with(|s| s.borrow_mut().scsi.pop_front()).unwrap_or((0, 0, vec![]));
            w32(sub + S_HOST_STATUS, host);
            w8(sub + S_SCSI_STATUS, status);
            for (i, b) in data.iter().enumerate() {
                w8(r32(request + R_BUFFER) + i as u32, u32::from(*b));
            }
            if routine != 0 {
                call_completion(routine, sub);
            }
            0
        }
        "alloc_subchannel" => {
            if SCRIPT.with(|s| s.borrow_mut().alloc.pop_front()) == Some(0) {
                log(format!("alloc_subchannel {} {} {} -> 0x0", a[0], a[1], a[2]));
                return 0;
            }
            let sub = with(|w| {
                let sub = w.heap_next;
                w.heap_next += 0x50;
                sub
            });
            w8(sub + S_CONTROLLER, a[0]);
            w8(sub + S_TARGET, a[1]);
            w8(sub + S_LUN, a[2]);
            log(format!("alloc_subchannel {} {} {} -> {sub:#x}", a[0], a[1], a[2]));
            sub
        }
        "free_subchannel" => {
            log(format!("free_subchannel {:#x}", a[0]));
            0
        }
        "adaptec_019914" => {
            log(format!("adaptec_019914 {:#x} {:#x}", a[0], a[1]));
            0
        }
        "volume_header_valid" => {
            let valid = SCRIPT.with(|s| s.borrow_mut().vh.pop_front()).unwrap_or(0);
            log(format!("volume_header_valid {:#x} -> {valid}", a[0]));
            valid
        }
        _ => unreachable!("{name}"),
    }
}

fn num(s: &str) -> u32 {
    match s.strip_prefix("0x") {
        Some(h) => u32::from_str_radix(h, 16).unwrap(),
        None => s.parse::<i64>().unwrap() as u32,
    }
}

/// A number, or the name of one of the stock command block templates or callbacks.
fn argument(s: &str) -> u32 {
    match s.strip_prefix("cdb:") {
        Some(name) => static_addr(match name {
            "inquiry" => &CDB_INQUIRY[..],
            "read10" => &CDB_READ10[..],
            "write10" => &CDB_WRITE10[..],
            "tur" => &CDB_TEST_UNIT_READY[..],
            "diag" => &CDB_SEND_DIAGNOSTIC[..],
            _ => panic!("template {name}"),
        }),
        None => match s.strip_prefix("cb:") {
            Some("02985c") => STOCK_02985C,
            Some("02987c") => STOCK_02987C,
            Some(name) => panic!("callback {name}"),
            None => num(s),
        },
    }
}

fn unhex(s: &str) -> Vec<u8> {
    if s == "-" {
        return vec![];
    }
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn set_static(name: &str, v: u32) {
    match name {
        "DISKERR" => *DISK_ERROR.get() = v,
        "CTRLS" => *CONTROLLER_COUNT.get() = v,
        "LOCKS" => *LOCKS_READY.get() = v,
        "ARPNEXT" => *ARP_NEXT.get() = v,
        "DEBUG" => set_debug(v != 0),
        _ => panic!("no static {name}"),
    }
}

fn static_value(name: &str) -> u32 {
    match name {
        "DISKERR" => *DISK_ERROR.get(),
        "CTRLS" => *CONTROLLER_COUNT.get(),
        "LOCKS" => *LOCKS_READY.get(),
        "ARPNEXT" => *ARP_NEXT.get(),
        "DEBUG" => u32::from(debug_enabled()),
        _ => panic!("no static {name}"),
    }
}

fn routine(address: u32) -> extern "C" fn(u32, u32) -> u32 {
    match address {
        STOCK_02985C => scsi_command_layer_fn_02985c,
        STOCK_02987C => scsi_command_layer_fn_02987c,
        _ => panic!("no routine at {address:#x}"),
    }
}

fn void(f: impl FnOnce()) -> u32 {
    f();
    0
}

fn call(name: &str, a: &[u32]) -> u32 {
    let arg = |i: usize| a.get(i).copied().unwrap_or(0);
    match name {
        "fn_022a20" => scsi_glue_fn_022a20(a[0], a[1], a[2], a[3], a[4]),
        "fn_022a74" => scsi_glue_fn_022a74(a[0], a[1], a[2]),
        "fn_022a98" => scsi_glue_fn_022a98(a[0], a[1], a[2]),
        "fn_022abc" => void(|| scsi_glue_fn_022abc(a[0], a[1])),
        "fn_022b00" => void(|| scsi_glue_fn_022b00(a[0])),
        "fn_022b3c" => scsi_glue_fn_022b3c(a[0]),
        "fn_022b5c" => void(|| scsi_glue_fn_022b5c(a[0])),
        "fn_02714c" => void(|| disk_dksc_fn_02714c(a[0])),
        "fn_027154" => disk_dksc_fn_027154(a[0]),
        "fn_027280" => unlisted_return_stub_027280(),
        "fn_027288" => void(|| disk_dksc_fn_027288(routine(a[0]), a[1], a[2], a[3])),
        "fn_0272c8" => disk_dksc_fn_0272c8(a[0], a[1]),
        "fn_027380" => disk_dksc_fn_027380(a[0]),
        "fn_0273a4" => disk_dksc_fn_0273a4(a[0]),
        "fn_027404" => disk_dksc_fn_027404(a[0]),
        "dkscstrategy" => dkscstrategy(a[0], a[1]),
        "fn_027578" => disk_dksc_fn_027578(a[0]),
        "fn_0275c8" => disk_dksc_fn_0275c8(a[0]),
        "fn_027664" => void(|| disk_dksc_fn_027664(a[0], a[1])),
        "fn_0276c8" => void(disk_dksc_fn_0276c8),
        "fn_0277ec" => disk_dksc_fn_0277ec(),
        "fn_027840" => void(|| disk_dksc_fn_027840(a[0])),
        "fn_027884" => void(|| disk_dksc_fn_027884(a[0])),
        "fn_0278fc" => void(|| disk_dksc_fn_0278fc(a[0], a[1], a[2])),
        "fn_027cb0" => void(|| disk_dksc_fn_027cb0(a[0], a[1], a[2])),
        "fn_027de4" => void(|| disk_dksc_fn_027de4(a[0], a[1], a[2], arg(3))),
        "fn_0283ac" => void(|| disk_dksc_fn_0283ac(a[0])),
        "fn_028690" => void(|| scsi_command_layer_fn_028690(a[0], a[1])),
        "fn_028774" => void(|| {
            scsi_command_layer_fn_028774(a[0]);
        }),
        "reqsense" => void(|| {
            reqsense(a[0]);
        }),
        "fn_028adc" => void(|| scsi_command_layer_fn_028adc(a[0], a[1])),
        "fn_028c0c" => scsi_command_layer_fn_028c0c(a[0], a[1], a[2], a[3], a[4]),
        "fn_028d58" => scsi_command_layer_fn_028d58(a[0], a[1], a[2], a[3], a[4], a[5], a[6]),
        "fn_028ed8" => scsi_command_layer_fn_028ed8(a[0], a[1], a[2]),
        "fn_02904c" => scsi_command_layer_fn_02904c(a[0], a[1], a[2]),
        "fn_029414" => void(|| scsi_command_layer_fn_029414(a[0])),
        "fn_0294c4" => void(|| scsi_command_layer_fn_0294c4(a[0])),
        "fn_029550" => scsi_command_layer_fn_029550(a[0], a[1]),
        "fn_029704" => scsi_command_layer_fn_029704(a[0], a[1]),
        "fn_0297e8" => void(|| scsi_command_layer_fn_0297e8(a[0], a[1], arg(2), arg(3))),
        "fn_02985c" => void(|| {
            scsi_command_layer_fn_02985c(a[0], a[1]);
        }),
        "fn_02987c" => void(|| {
            scsi_command_layer_fn_02987c(a[0], arg(1));
        }),
        "fn_02989c" => scsi_command_layer_fn_02989c(a[0]),
        "fn_02992c" => scsi_command_layer_fn_02992c(a[0]),
        "fn_0299b0" => void(|| scsi_command_layer_fn_0299b0(a[0])),
        "fn_029b4c" => scsi_command_layer_fn_029b4c(a[0], a[1]),
        _ => panic!("no routine {name}"),
    }
}

fn start_scenario() {
    reset();
    set_lower(mock);
    SCRIPT.with(|s| *s.borrow_mut() = Script::default());
    for name in ["DISKERR", "CTRLS", "LOCKS", "ARPNEXT", "DEBUG"] {
        set_static(name, 0);
    }
}

fn watched(a: u32) -> bool {
    WATCHED.iter().any(|(lo, hi)| (*lo..*hi).contains(&a))
}

#[test]
fn routines_do_what_stock_does() {
    // CTRLS is the PCI bridge's controller limit, which the PCI scenarios also set
    let _g = crate::pci::tests::lock();
    let mut scenario = String::new();
    let (mut calls, mut checked) = (0, 0);
    let mut lines = STOCK.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).peekable();
    while let Some(line) = lines.next() {
        let f: Vec<&str> = line.split(' ').collect();
        match f[0] {
            "SCEN" => {
                scenario = f[1].to_string();
                start_scenario();
            }
            "W32" => w32(num(f[1]), num(f[2])),
            "W16" => w16(num(f[1]), num(f[2])),
            "W8" => w8(num(f[1]), num(f[2])),
            "STR" => unhex(f[2]).iter().enumerate().for_each(|(i, b)| w8(num(f[1]) + i as u32, u32::from(*b))),
            "SET" => set_static(f[1], num(f[2])),
            "SCRIPT" => SCRIPT.with(|s| {
                let mut s = s.borrow_mut();
                match f[1] {
                    "scsi" => s.scsi.push_back((num(f[2]), num(f[3]), unhex(f[4]))),
                    "alloc" => s.alloc.push_back(num(f[2])),
                    "vh" => s.vh.push_back(num(f[2])),
                    _ => panic!("script {line}"),
                }
            }),
            "CALL" => {
                let args: Vec<u32> = f[2..].iter().filter(|v| !v.is_empty()).map(|v| argument(v)).collect();
                let _ = take_log();
                track_start();
                let ret = call(f[1], &args);
                SCRIPT.with(|s| *s.borrow_mut() = Script::default());
                let (got_log, got_mem) = (take_log(), track_changes());
                let (mut want_log, mut want_mem, mut want_ret, mut want_statics) = (vec![], vec![], None, vec![]);
                while let Some(next) = lines.peek() {
                    let g: Vec<&str> = next.split(' ').collect();
                    match g[0] {
                        "RET" => want_ret = Some(g[1].to_string()),
                        "LOG" => want_log.push(next[4..].to_string()),
                        "MEM" => want_mem.push((num(g[1]), num(g[2]))),
                        "STATIC" => want_statics.push((g[1].to_string(), num(g[2]))),
                        _ => break,
                    }
                    lines.next();
                }
                let ctx = format!("{scenario}: {line}");
                if let Some(want) = want_ret.filter(|w| w != "-") {
                    assert_eq!(format!("{ret:#x}"), want, "{ctx}: return value");
                }
                assert_eq!(got_log, want_log, "{ctx}: log");
                let got_mem: Vec<(u32, u32)> = got_mem.into_iter().filter(|(a, _)| watched(*a)).collect();
                assert_eq!(got_mem, want_mem, "{ctx}: changed words");
                for (name, v) in want_statics {
                    assert_eq!(static_value(&name), v, "{ctx}: static {name}");
                }
                calls += 1;
                checked += want_log.len() + want_mem.len();
            }
            other => panic!("fixture line {other}"),
        }
    }
    assert!(calls >= 100, "{calls} calls, {checked} lines checked");
}

/// Stock keeps one word for the controller limit: the PCI bridge set-up stores it and the disk driver's open tests it.
#[test]
fn the_disk_driver_reads_the_limit_the_pci_set_up_stores() {
    assert!(std::ptr::eq(CONTROLLER_COUNT.as_ptr(), crate::pci::SCSI_CONTROLLER_LIMIT.as_ptr()));
}
