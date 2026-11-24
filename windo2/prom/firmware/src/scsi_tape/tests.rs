//! The driver against SGI's routines under an emulator (tests/record/scsi_tape_stock.py): each case
//! scripts the adapter's answers and compares the requests made, the returns and the memory left.

use super::ext;
use super::*;
use crate::config_tree_core::ext as sim;

const FIXTURE: &str = include_str!("../../tests/scsi_tape_stock.txt");

fn num(s: &str) -> u32 {
    match s.strip_prefix("0x") {
        Some(h) => u32::from_str_radix(h, 16).unwrap(),
        None => s.parse::<i64>().unwrap() as u32,
    }
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn reset() {
    sim::reset();
    ext::reset();
    *UNIT_TABLE.get() = [0; ADAPTER_ROWS * TARGETS];
    *IO_REQUEST.get() = [0; (REQUEST_SIZE / 4) as usize];
    *POSITION.get() = 0;
    *SCSI_ERROR.get() = 0;
    *MAX_ADAPTER.get() = 0;
}

fn call(name: &str, a: &[u32]) -> u32 {
    match name {
        "drv" => scsi_tape_fn_035d6c(0, a[0]),
        "f035838" => scsi_tape_fn_035838(a[0], a[1]),
        "f035e1c" => scsi_tape_fn_035e1c(a[0], a[1]),
        "f035f3c" => scsi_tape_fn_035f3c(a[0], a[1]),
        "f038c78" => scsi_tape_fn_038c78(a[0]),
        "f039020" => scsi_tape_fn_039020(a[0]),
        "f037da8" => {
            scsi_tape_fn_037da8(a[0]);
            ext::note(format!("state={:x} recovered={:x}", state(a[0]), sim::r32(a[0] + U_RECOVERED)));
            0
        }
        "f03699c" => {
            scsi_tape_fn_03699c(a[0]);
            ext::note(format!(
                "status={:x} flags={:x} resid={:x} len={:x}",
                sim::r8(a[0] + R_STATUS),
                sim::r32(a[0] + R_FLAGS),
                sim::r32(a[0] + R_RESIDUAL),
                sim::r32(a[0] + R_LENGTH)
            ));
            0
        }
        "f0363f0" | "f0365f8" => {
            if name == "f0363f0" { scsi_tape_fn_0363f0(a[0], a[1]) } else { scsi_tape_fn_0365f8(a[0], a[1]) }
            ext::note(format!("err={:x}", *SCSI_ERROR.get()));
            0
        }
        "f038cc0" => scsi_tape_fn_038cc0(a[0], a[1]),
        "f03636c" => scsi_tape_fn_03636c(a[0]),
        "f0384b4" => {
            let r = scsi_tape_fn_0384b4(a[0]);
            let req = sim::r32(a[0] + U_REQUEST);
            ext::note(format!(
                "state={:x} recovered={:x} status={:x} flags={:x} resid={:x}",
                state(a[0]),
                sim::r32(a[0] + U_RECOVERED),
                sim::r8(req + R_STATUS),
                sim::r32(req + R_FLAGS),
                sim::r32(req + R_RESIDUAL)
            ));
            r
        }
        _ => panic!("unknown call {name}"),
    }
}

/// The words at `at`, as text, with the address of the shared request block named.
fn words(at: u32, len: u32, ioreq: u32) -> String {
    (0..len / 4)
        .map(|i| {
            let w = sim::r32(at + 4 * i);
            if w == ioreq { "IOREQ".to_string() } else { format!("{w:x}") }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn dump_unit(adapter: u32, target: u32, ioreq: u32) -> String {
    let unit = unit_at(adapter, target);
    if unit == 0 {
        return "none".into();
    }
    let parts = [
        words(unit, UNIT_SIZE, ioreq),
        words(sim::r32(unit + U_REQUEST), REQUEST_SIZE, ioreq),
        words(sim::r32(unit + U_REQUEST_SENSE), REQUEST_SIZE, ioreq),
        words(sim::r32(unit + U_BUFFER), 0x28, ioreq),
        words(sim::r32(unit + U_SUB), 0x20, ioreq),
    ];
    parts.join(" | ")
}

fn run_case(name: &str, lines: &[&str]) -> (Vec<String>, Vec<String>) {
    reset();
    let ioreq = sim::addr_of_static(&IO_REQUEST);
    let (mut got, mut want) = (vec![], vec![]);
    let mut watches: Vec<Vec<&str>> = vec![];
    for line in lines {
        let t: Vec<&str> = line.split_whitespace().collect();
        match t[0] {
            "MEM" => {
                for (i, b) in unhex(t[2]).iter().enumerate() {
                    sim::w8(num(t[1]) + i as u32, u32::from(*b));
                }
            }
            "GLOBAL" => match t[1] {
                "ERR" => *SCSI_ERROR.get() = num(t[2]),
                "POS" => *POSITION.get() = num(t[2]),
                "MAXADAPTER" => *MAX_ADAPTER.get() = num(t[2]),
                _ => panic!("{name}: global {}", t[1]),
            },
            "RESP" => ext::push_response(
                num(t[1]),
                ext::Response {
                    adapter_error: num(t[2]),
                    status: num(t[3]),
                    residue: (t[4] != "-").then(|| num(t[4])),
                    data: if t[5] == "-" { vec![] } else { unhex(t[5]) },
                },
            ),
            "SUB" => ext::push_sub_address(num(t[1])),
            "WATCH" => watches.push(t),
            "CALL" => {
                let args: Vec<u32> = t[2..].iter().map(|a| num(a)).collect();
                let r = call(t[1], &args);
                got.push(format!("RET {r:x}"));
                got.extend(ext::take_log().into_iter().map(|l| format!("LOG {l}")));
            }
            "RET" | "LOG" | "DUMP" | "GLOB" => want.push(line.trim().to_string()),
            _ => panic!("{name}: line {line}"),
        }
    }
    for w in watches {
        let text = match w[1] {
            "unit" => format!("DUMP unit {} {} {}", w[2], w[3], dump_unit(num(w[2]), num(w[3]), ioreq)),
            "mem" => format!("DUMP mem {} {} {}", w[2], w[3], words(num(w[2]), num(w[3]), ioreq)),
            "ioreq" => format!("DUMP ioreq {}", words(ioreq, REQUEST_SIZE, ioreq)),
            _ => panic!("{name}: watch {}", w[1]),
        };
        got.push(text);
    }
    got.push(format!("GLOB ERR {:x}", *SCSI_ERROR.get()));
    got.push(format!("GLOB POS {:x}", *POSITION.get()));
    (got, want)
}

#[test]
fn replays_the_stock_recording() {
    let mut count = 0;
    let mut name = "";
    let mut body: Vec<&str> = vec![];
    for line in FIXTURE.lines().chain(std::iter::once("END")) {
        if let Some(n) = line.strip_prefix("CASE ") {
            name = n;
            body.clear();
        } else if line == "END" {
            if !body.is_empty() {
                let (got, want) = run_case(name, &body);
                if let Some(i) = (0..got.len().max(want.len())).find(|i| got.get(*i) != want.get(*i)) {
                    panic!("case {name}, line {i}:\n  ours  {:?}\n  stock {:?}", got.get(i), want.get(i));
                }
                count += 1;
                body.clear();
            }
        } else if !line.starts_with('#') && !line.is_empty() {
            body.push(line);
        }
    }
    assert!(count > 0);
}
